use super::*;
use std::fs;
use std::path::PathBuf;
use std::time::{Duration, SystemTime};

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("gatekeeper-packs-{name}-{}", std::process::id()));
    fs::remove_dir_all(&dir).ok();
    dir
}

fn set_past_mtime(path: &Path) -> SystemTime {
    let past = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000_000);
    fs::File::options()
        .write(true)
        .open(path)
        .expect("open")
        .set_modified(past)
        .expect("set_modified");
    fs::metadata(path)
        .expect("metadata")
        .modified()
        .expect("mtime")
}

#[test]
fn bug_393_materialize_twice_leaves_unchanged_mtime_alone() {
    let dir = scratch("unchanged-mtime");
    materialize("rust/files/", &dir).expect("first materialize");
    let clippy = dir.join("clippy.toml");
    let before = set_past_mtime(&clippy);

    materialize("rust/files/", &dir).expect("second materialize");

    let after = fs::metadata(&clippy)
        .expect("metadata")
        .modified()
        .expect("mtime");
    assert_eq!(after, before);
    fs::remove_dir_all(&dir).ok();
}

#[test]
fn materialize_rewrites_changed_file() {
    let dir = scratch("rewrites-changed");
    materialize("rust/files/", &dir).expect("first materialize");
    let clippy = dir.join("clippy.toml");
    let expected = fs::read(&clippy).expect("expected bytes");
    fs::write(&clippy, b"stale = true\n").expect("corrupt");
    let before = set_past_mtime(&clippy);

    materialize("rust/files/", &dir).expect("second materialize");

    assert_eq!(fs::read(&clippy).expect("rewritten bytes"), expected);
    let after = fs::metadata(&clippy)
        .expect("metadata")
        .modified()
        .expect("mtime");
    assert_ne!(after, before);
    fs::remove_dir_all(&dir).ok();
}

#[cfg(unix)]
#[test]
fn lay_keeps_script_mtime_and_restores_exec_mode() {
    use std::os::unix::fs::PermissionsExt as _;

    let dir = scratch("script-mode");
    let script = dir.join("run.sh");
    let bytes = b"#!/bin/sh\necho ok\n";

    lay(&script, bytes).expect("first lay");
    assert_eq!(
        fs::metadata(&script).expect("meta").permissions().mode() & 0o777,
        0o755
    );
    let before = set_past_mtime(&script);

    lay(&script, bytes).expect("second lay");
    assert_eq!(
        fs::metadata(&script)
            .expect("meta")
            .modified()
            .expect("mtime"),
        before
    );

    fs::set_permissions(&script, fs::Permissions::from_mode(0o644)).expect("chmod 644");
    lay(&script, bytes).expect("third lay restores mode");
    assert_eq!(
        fs::metadata(&script).expect("meta").permissions().mode() & 0o777,
        0o755
    );
    assert_eq!(
        fs::metadata(&script)
            .expect("meta")
            .modified()
            .expect("mtime"),
        before
    );
    fs::remove_dir_all(&dir).ok();
}

#[test]
fn a_pinned_tool_is_found_by_its_name() {
    let (path, text) = tool_file("farrier").expect("farrier");
    assert_eq!(path, "core/tools/farrier.toml");
    assert!(text.contains("[asset.aarch64-apple-darwin]"));
    assert!(tool_file("nope").is_none());
    let files: Vec<_> = tool_files().collect();
    assert!(
        files.len() > 5
            && files
                .iter()
                .all(|(n, p, _)| p.ends_with(&format!("/tools/{n}.toml")))
    );
    let gates: Vec<_> = under("core/gates/").map(|(rel, _)| rel).collect();
    assert!(gates.contains(&"arch.toml"), "{gates:?}");
}

fn read(body: &str) -> std::result::Result<GateId, String> {
    let head = "about = \"a\"\nfix = \"f\"\nbudget_secs = 1\n";
    let pack = pack_file(PackId::Core).expect("pack");
    let gate = parse_gate(PackId::Local, "g.toml", &format!("{head}{body}"), &pack);
    gate.map(|g| g.id).map_err(|e| e.0)
}

#[test]
fn a_gate_names_only_checks_tools_and_uploads_there_are() {
    let upload =
        |name: &str, paths: &str| format!("[[upload]]\nname = \"{name}\"\npaths = [{paths}]\n");
    let run = "run = \"x\"\n";
    for good in [
        run.to_owned(),
        "run = \"{tool:farrier} x\"\n".to_owned(),
        "[[step]]\ntool = \"farrier\"\n[[step]]\ncheck = \"docs\"\n".to_owned(),
        [run, &upload("a", "\"x\""), &upload("b", "\"x\"")].concat(),
    ] {
        assert!(read(&good).is_ok(), "{good}: {:?}", read(&good));
    }
    let unique = |n: &str| {
        format!(
            "g.toml: [[upload]] `{n}` needs a unique name of lowercase letters, digits and dashes, and paths"
        )
    };
    for (bad, want) in [
        ([run, &upload("A", "\"x\"")].concat(), unique("A")),
        ([run, &upload("a", "")].concat(), unique("a")),
        (
            [run, &upload("a", "\"x\""), &upload("a", "\"y\"")].concat(),
            unique("a"),
        ),
        (
            "[[step]]\ncheck = \"nope\"\n".to_owned(),
            "g.toml: no built-in check `nope`".to_owned(),
        ),
        (
            "[[step]]\ntool = \"nope\"\n".to_owned(),
            "g.toml: no pinned tool `nope`".to_owned(),
        ),
        (
            "run = \"{tool:farrier} {tool:nope}\"\n".to_owned(),
            "g.toml: {tool:nope} is no pinned tool".to_owned(),
        ),
    ] {
        assert_eq!(read(&bad), Err(want), "{bad}");
    }
}

#[test]
fn a_law_holds_only_files_there_are() {
    let law = |glob: &str| {
        format!(
            "about = \"a\"\nfix = \"f\"\nbudget_secs = 1\nrun = \"x\"\n[law]\nholds = [\"{glob}\"]\n"
        )
    };
    let gate = ".gatekeeper/gates/one.toml";
    let dir = crate::testing::Dir::of("packs-law", &[(gate, &law("src/*.rs")), ("src/a.rs", "")]);
    let ids: Vec<String> = local_gates(dir.path())
        .expect("gates")
        .iter()
        .map(|g| g.id.to_string())
        .collect();
    assert_eq!(ids, ["local/one"]);
    dir.write(gate, &law("src/*.ts"));
    let err = local_gates(dir.path()).expect_err("no such file");
    let want = ".gatekeeper/gates/one.toml: [law] holds `src/*.ts`, which matches no file";
    assert_eq!(err.0, want);
}

#[test]
fn a_repo_s_own_gate_stands_in_for_the_pack_gate_of_its_name() {
    let own = "about = \"a\"\nfix = \"f\"\nbudget_secs = 1\nrun = \"x\"\n";
    let dir = crate::testing::Dir::of("packs-own", &[(".gatekeeper/gates/docs.toml", own)]);
    let config = Config::default();
    let gates = configured_packs([PackId::Core], &config, dir.path()).expect("gates");
    let ids: Vec<String> = gates.iter().map(|g| g.id.to_string()).collect();
    let has = |id: &str| ids.iter().any(|i| i == id);
    assert!(
        has("local/docs") && !has("core/docs") && has("core/arch"),
        "{ids:?}"
    );
}

#[test]
fn a_tool_is_a_toml_file_of_a_pack_s_own_tools_folder() {
    assert_eq!(tool_name("core/tools/farrier.toml"), Some("farrier"));
    for other in [
        "core/tools/farrier.sh",
        "core/tools/old/farrier.toml",
        "core/fixtures/tools/farrier.toml",
        "core/gates/docs.toml",
    ] {
        assert_eq!(tool_name(other), None, "{other}");
    }
}
