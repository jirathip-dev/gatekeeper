use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use toml::Value;

const OLD: &str = env!("CARGO_PKG_VERSION");

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn read(rel: &str) -> String {
    fs::read_to_string(root().join(rel)).unwrap_or_else(|e| panic!("{rel}: {e}"))
}

fn next_patch(v: &str) -> String {
    let (head, patch) = v.rsplit_once('.').expect("x.y.z");
    format!("{head}.{}", patch.parse::<u64>().expect("patch") + 1)
}

fn bump(text: &str, template: &str, count: usize, rel: &str, new: &str) -> String {
    let (prefix, suffix) = template.split_once("{version}").expect("{version}");
    let from = format!("{prefix}{OLD}{suffix}");
    assert_eq!(text.matches(&from).count(), count, "{rel}: `{from}`");
    text.replace(&from, &format!("{prefix}{new}{suffix}"))
}

fn bumped(new: &str) -> BTreeMap<String, String> {
    let spec: Value = toml::from_str(&read(".drover/release.toml")).expect("release.toml");
    let mut files = BTreeMap::new();
    for t in spec["target"].as_array().expect("[[target]]") {
        let (rel, template, count) = match t["kind"].as_str() {
            Some("cargo") => (
                "Cargo.toml",
                "[workspace.package]\nversion = \"{version}\"",
                1,
            ),
            Some("pattern") => (
                t["path"].as_str().expect("path"),
                t["match"].as_str().expect("match"),
                t.get("count").map_or(1, |c| {
                    usize::try_from(c.as_integer().expect("count")).expect("count")
                }),
            ),
            other => panic!("unexpected target kind {other:?}"),
        };
        let text = files.remove(rel).unwrap_or_else(|| read(rel));
        files.insert(rel.to_owned(), bump(&text, template, count, rel, new));
    }
    files
}

fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).expect("dir").flatten() {
        let p = entry.path();
        if p.is_dir() {
            walk(&p, out);
        } else {
            out.push(p);
        }
    }
}

fn generated() -> Vec<String> {
    let arch: Value = toml::from_str(&read(".drover/arch.toml")).expect("arch.toml");
    let mut out = Vec::new();
    for g in arch["generated"].as_array().expect("generated") {
        let g = g.as_str().expect("path");
        if g == "Cargo.lock" {
            continue;
        }
        match g.strip_suffix("/**") {
            Some(dir) => {
                let mut paths = Vec::new();
                walk(&root().join(dir), &mut paths);
                let base = root();
                out.extend(paths.iter().map(|p| {
                    p.strip_prefix(&base)
                        .expect("under root")
                        .to_string_lossy()
                        .into_owned()
                }));
            }
            None => out.push(g.to_owned()),
        }
    }
    out
}

#[test]
fn bug_368_a_patch_bump_of_the_release_targets_leaves_no_generated_file_or_fixture_pin_on_the_old_version()
 {
    let new = next_patch(OLD);
    let files = bumped(&new);
    let stale: Vec<String> = generated()
        .into_iter()
        .filter(|rel| {
            files
                .get(rel)
                .cloned()
                .unwrap_or_else(|| read(rel))
                .contains(OLD)
        })
        .collect();
    assert!(
        stale.is_empty(),
        "generated files still on {OLD} after the bump: {stale:?}"
    );
    for case in ["law-changed-with-pin-moved", "list-grew-with-pin-moved"] {
        let rel = format!("packs/core/fixtures/ratchet/{case}/.gatekeeper/config.toml");
        let config: Value = toml::from_str(&files[&rel]).expect("fixture config");
        assert_eq!(
            config["pin"]["version"].as_str(),
            Some(new.as_str()),
            "{rel}"
        );
    }
    let cargo: Value = toml::from_str(&files["Cargo.toml"]).expect("Cargo.toml");
    assert_eq!(
        cargo["workspace"]["package"]["version"].as_str(),
        Some(new.as_str())
    );
}
