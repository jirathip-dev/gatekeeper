use crate::ci;
use crate::support::{CONFIG, gk, repo, report};
use std::fs;
use std::path::Path;

fn pinned_sha256(tool: &str, target: &str) -> String {
    let path =
        Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../../packs/core/tools/{tool}.toml"));
    let text = fs::read_to_string(path).expect("tool file");
    let table = format!("[asset.{target}]");
    let after = text.split_once(&table).expect("an asset for this target").1;
    let sha = after.split_once("sha256 = \"").expect("sha256").1;
    sha[..64].to_owned()
}

#[test]
fn a_run_line_gets_a_pinned_tool_by_name_from_the_cache_in_under_2_s_and_an_unpinned_name_is_refused()
 {
    let Some(target) = gatekeeper_engine::fetch::host_target() else {
        return;
    };
    let gate = "about = \"uses a tool\"\nfix = \"none\"\nbudget_secs = 5\nrun = \"{tool:actionlint} > used\"\n";
    let root = repo("check-tool", CONFIG, &[("tool", gate)]);
    let cached = root
        .join("cache/gatekeeper/tools")
        .join(pinned_sha256("actionlint", target));
    fs::create_dir_all(&cached).expect("cache dir");
    fs::write(
        cached.join("actionlint"),
        "#!/bin/sh\necho cached actionlint\n",
    )
    .expect("stub");
    let mode = std::os::unix::fs::PermissionsExt::from_mode(0o755);
    fs::set_permissions(cached.join("actionlint"), mode).expect("executable");
    let (code, out) = gk(&root, &["check"], &[]);
    let took = report(&root)["jobs"][0]["gates"][0]["took"].as_u64();
    ci::assert_under(
        std::time::Duration::from_millis(took.expect("took")),
        std::time::Duration::from_secs(2),
        "a pinned tool from the cache",
    );
    assert_eq!(code, 0, "{out}");
    assert_eq!(
        fs::read_to_string(root.join("used")).expect("ran"),
        "cached actionlint\n"
    );

    let gate =
        "about = \"uses a tool\"\nfix = \"none\"\nbudget_secs = 5\nrun = \"{tool:drover} x\"\n";
    let (code, out) = gk(
        &repo("check-tool-drover", CONFIG, &[("tool", gate)]),
        &["check"],
        &[],
    );
    assert_eq!(code, 2, "{out}");
    assert!(out.contains("{tool:drover} is no pinned tool"), "{out}");
}
