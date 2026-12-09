use std::fs;
use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn checkout(name: &str, tool: &str, text: &str, published: bool) -> PathBuf {
    let t = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    if t.exists() {
        fs::remove_dir_all(&t).expect("clean");
    }
    for dir in ["bin", "home", "repo/scripts", "repo/packs/x/tools"] {
        fs::create_dir_all(t.join(dir)).expect("dir");
    }
    fs::copy(
        repo().join("scripts/tools.sh"),
        t.join("repo/scripts/tools.sh"),
    )
    .expect("copy");
    fs::write(t.join("repo/packs/x/tools").join(tool), text).expect("tool");
    let curl = t.join("bin/curl");
    fs::write(
        &curl,
        format!("#!/bin/sh\nexit {}\n", if published { 0 } else { 22 }),
    )
    .expect("curl");
    fs::set_permissions(&curl, fs::Permissions::from_mode(0o755)).expect("chmod");
    t.canonicalize().expect("canonical")
}

fn build(t: &Path) -> Output {
    let path = format!(
        "{}:{}",
        t.join("bin").display(),
        std::env::var("PATH").unwrap_or_default()
    );
    Command::new("sh")
        .arg(t.join("repo/scripts/tools.sh"))
        .arg("build")
        .env_remove("GITHUB_WORKSPACE")
        .env("PATH", path)
        .env("HOME", t.join("home"))
        .output()
        .expect("tools.sh runs")
}

const PROBE: &str = r#"version = "1.0.0"

[build]
targets = ["aarch64-apple-darwin"]
budget_minutes = 1
bin = "bin/probe"
script = """
mkdir -p "$OUT/bin"
test -f "$REPO_ROOT/packs/x/tools/probe.toml"
echo "root=$REPO_ROOT version=$VERSION"
"""
"#;

#[test]
fn a_build_script_gets_the_checkout_root_in_repo_root_with_no_forge_variable_set() {
    let t = checkout("tools-repo-root", "probe.toml", PROBE, false);
    let out = build(&t);
    let text = String::from_utf8_lossy(&out.stdout);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{text}{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        text.contains(&format!("root={} version=1.0.0", t.join("repo").display())),
        "{text}"
    );
}

#[test]
fn the_anti_slop_swift_build_keeps_its_published_tag() {
    let toml =
        fs::read_to_string(repo().join("packs/swift/tools/anti-slop-swift.toml")).expect("tool");
    let t = checkout("tools-anti-slop-tag", "anti-slop-swift.toml", &toml, true);
    let out = build(&t);
    let text = String::from_utf8_lossy(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{text}");
    assert!(
        text.contains("tool-anti-slop-swift-1.0.0-4adb00ead57d: published already, not rebuilt"),
        "{text}"
    );
    assert!(
        toml.contains("/tool-anti-slop-swift-1.0.0-4adb00ead57d/1/"),
        "{toml}"
    );
}

#[test]
fn no_pack_build_script_reads_a_github_variable() {
    let mut scripts = 0;
    for pack in fs::read_dir(repo().join("packs")).expect("packs").flatten() {
        for tool in fs::read_dir(pack.path().join("tools"))
            .into_iter()
            .flatten()
            .flatten()
        {
            let text = fs::read_to_string(tool.path()).expect("tool");
            let Some((_, build)) = text.split_once("\n[build]\n") else {
                continue;
            };
            scripts += 1;
            assert!(
                !build.contains("GITHUB_"),
                "{}: a [build] script reads a GITHUB_* variable; use $REPO_ROOT",
                tool.path().display()
            );
        }
    }
    assert!(scripts > 0);
}
