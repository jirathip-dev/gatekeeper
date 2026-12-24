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
    tools(t, "build")
}

fn tools(t: &Path, step: &str) -> Output {
    let path = format!(
        "{}:{}",
        t.join("bin").display(),
        std::env::var("PATH").unwrap_or_default()
    );
    Command::new("sh")
        .arg(t.join("repo/scripts/tools.sh"))
        .arg(step)
        .env_remove("GITHUB_WORKSPACE")
        .env("PATH", path)
        .env("HOME", t.join("home"))
        .env("T", t)
        .output()
        .expect("tools.sh runs")
}

const DOWNLOAD: &str = "https://github.com/jirathip-dev/gatekeeper/releases/download";
const NET: &str = r#"#!/bin/sh
out= url=
while [ $# -gt 0 ]; do
  case "$1" in -o) out=$2; shift ;; http*) url=$1 ;; esac
  shift
done
echo "$url" >> "$T/curl.log"
case "$url" in
https://github.com/jirathip-dev/gatekeeper/releases/download/*) [ -f "$T/published" ] || exit 22 ;;
https://gitlab.com/*) f="$T/gitlab/${url##*/}"; [ -f "$f" ] || exit 22; cp "$f" "$out" ;;
*) exit 6 ;;
esac
"#;
const GH: &str = "#!/bin/sh\nprintf '%s\\n' \"$@\" > \"$T/gh.args\"\n";

fn network(t: &Path) {
    for (name, text) in [("curl", NET), ("gh", GH)] {
        let path = t.join("bin").join(name);
        fs::write(&path, text).expect("fake");
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).expect("chmod");
    }
    fs::create_dir_all(t.join("gitlab")).expect("gitlab");
}

fn sha256(path: &Path) -> String {
    let out = Command::new("shasum")
        .args(["-a", "256"])
        .arg(path)
        .output()
        .expect("shasum");
    String::from_utf8_lossy(&out.stdout)[..64].to_owned()
}

fn forge(t: &Path, tag: &str) -> PathBuf {
    t.join("home/forge/releases/gatekeeper/tools").join(tag)
}

fn built_probe(name: &str) -> (PathBuf, String) {
    let t = checkout(name, "probe.toml", PROBE, false);
    assert_eq!(build(&t).status.code(), Some(0));
    let tag = fs::read_dir(t.join("repo/dist"))
        .expect("dist")
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .find(|n| n.starts_with("tool-probe-1.0.0-"))
        .expect("a built tool");
    network(&t);
    (t, tag)
}

#[test]
fn stage_publishes_a_built_tool_as_its_own_github_release_with_its_sha256sums() {
    let (t, tag) = built_probe("tools-stage-built");
    let out = tools(&t, "stage");
    let text = String::from_utf8_lossy(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{out:?}");
    let file = "probe-1.0.0-aarch64-apple-darwin.tar.gz";
    let d = forge(&t, &tag);
    assert_eq!(
        fs::read_to_string(d.join("SHA256SUMS")).expect("sums"),
        format!("{}  {file}\n", sha256(&d.join(file)))
    );
    let args = fs::read_to_string(t.join("gh.args")).expect("published");
    assert!(
        args.starts_with(&format!(
            "release\ncreate\n{tag}\n--repo\njirathip-dev/gatekeeper\n"
        )),
        "{args}"
    );
    assert!(args.contains("--latest=false\n"), "{args}");
    assert!(
        args.ends_with(&format!(
            "{}\n{}\n",
            d.join(file).display(),
            d.join("SHA256SUMS").display()
        )),
        "{args}"
    );
    assert!(
        text.contains(&format!("url = \"{DOWNLOAD}/{tag}/{file}\"")),
        "{text}"
    );
}

#[test]
fn stage_never_replaces_a_tool_already_published_on_github() {
    let (t, tag) = built_probe("tools-stage-published");
    fs::write(t.join("published"), "").expect("published");
    let out = tools(&t, "stage");
    assert_eq!(out.status.code(), Some(0), "{out:?}");
    assert!(
        String::from_utf8_lossy(&out.stdout)
            .contains(&format!("{tag}: published already, never replaced")),
        "{out:?}"
    );
    assert!(!t.join("gh.args").exists());
    assert!(!forge(&t, &tag).exists());
}

const SLOP_TAG: &str = "tool-anti-slop-swift-1.0.0-4adb00ead57d";
const SLOP_FILE: &str = "anti-slop-swift-1.0.0-aarch64-apple-darwin.tar.gz";

fn pinned_on_gitlab(name: &str, served: &str, pin_served: bool) -> PathBuf {
    let toml =
        fs::read_to_string(repo().join("packs/swift/tools/anti-slop-swift.toml")).expect("tool");
    let t = checkout(name, "anti-slop-swift.toml", &toml, false);
    network(&t);
    let archive = t.join("gitlab").join(SLOP_FILE);
    fs::write(&archive, served).expect("served");
    if pin_served {
        let (_, rest) = toml.split_once("sha256 = \"").expect("a pinned sha256");
        let toml = toml.replace(&rest[..64], &sha256(&archive));
        fs::write(t.join("repo/packs/x/tools/anti-slop-swift.toml"), toml).expect("pin");
    }
    t
}

#[test]
fn stage_copies_a_tool_pinned_before_github_from_gitlab_unchanged_and_publishes_it() {
    let t = pinned_on_gitlab("tools-stage-copy", "the archive gitlab holds", true);
    let out = tools(&t, "stage");
    assert_eq!(out.status.code(), Some(0), "{out:?}");
    let d = forge(&t, SLOP_TAG);
    assert_eq!(
        fs::read_to_string(d.join(SLOP_FILE)).expect("copied"),
        "the archive gitlab holds"
    );
    assert_eq!(
        fs::read_to_string(d.join("SHA256SUMS")).expect("sums"),
        format!("{}  {SLOP_FILE}\n", sha256(&d.join(SLOP_FILE)))
    );
    let args = fs::read_to_string(t.join("gh.args")).expect("published");
    assert!(
        args.starts_with(&format!("release\ncreate\n{SLOP_TAG}\n")),
        "{args}"
    );
    let curl = fs::read_to_string(t.join("curl.log")).expect("curl");
    assert!(
        curl.contains(&format!("/{SLOP_TAG}/1/{SLOP_FILE}\n")),
        "{curl}"
    );
}

#[test]
fn stage_refuses_a_gitlab_archive_whose_sha256_is_not_the_pin() {
    let t = pinned_on_gitlab("tools-stage-copy-differs", "not the pinned archive", false);
    let out = tools(&t, "stage");
    assert_eq!(out.status.code(), Some(1), "{out:?}");
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("is not the pinned"),
        "{out:?}"
    );
    assert!(!t.join("gh.args").exists());
    assert!(!forge(&t, SLOP_TAG).exists());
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
fn bug_335_a_build_script_gets_the_checkout_root_in_repo_root_with_no_forge_variable_set() {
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
        toml.contains("/releases/download/tool-anti-slop-swift-1.0.0-4adb00ead57d/"),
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
