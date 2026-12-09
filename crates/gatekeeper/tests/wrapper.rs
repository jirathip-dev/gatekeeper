#[path = "scripts/release.rs"]
mod release;
#[path = "scripts/tools.rs"]
mod tools;

use std::fs;
use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::process::Command;

const FAKE: &[u8] = b"#!/bin/sh\necho \"pinned gatekeeper: $*\"\n";

fn sha256(path: &Path) -> String {
    let out = Command::new("sh")
        .args([
            "-c",
            "{ sha256sum \"$0\" 2>/dev/null || shasum -a 256 \"$0\"; } | cut -d' ' -f1",
        ])
        .arg(path)
        .output()
        .expect("sha256");
    String::from_utf8_lossy(&out.stdout).trim().to_owned()
}

fn consumer(name: &str) -> (PathBuf, PathBuf, String) {
    consumer_of(name, "9.9.9")
}

fn consumer_of(name: &str, version: &str) -> (PathBuf, PathBuf, String) {
    let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    if root.exists() {
        fs::remove_dir_all(&root).expect("clean");
    }
    fs::create_dir_all(root.join(".gatekeeper")).expect("dir");
    let wrapper = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packs/core/files/run");
    fs::copy(&wrapper, root.join(".gatekeeper/run")).expect("wrapper");
    let fake = root.join("fake");
    fs::write(&fake, FAKE).expect("fake");
    let sum = sha256(&fake);
    let config = format!(
        "packs = [\"core\"]\nintegration = \"staging\"\n\n[pin]\nversion = \"{version}\"\n\
         x86_64-unknown-linux-gnu = \"{sum}\"\naarch64-apple-darwin = \"{sum}\"\n"
    );
    fs::write(root.join(".gatekeeper/config.toml"), config).expect("config");
    let cached = root.join("cache/gatekeeper/bin").join(&sum);
    fs::create_dir_all(&cached).expect("cache");
    (root, cached.join("gatekeeper"), sum)
}

const URL: &str = "https://gitlab.com/api/v4/projects/guyjrt%2Fgatekeeper/packages/generic/gatekeeper/9.9.9/gatekeeper-";
const OLD_URL: &str = "https://gitlab.com/api/v4/projects/guyjrt%2Fgatekeeper-releases/packages/generic/gatekeeper/1.10.3/gatekeeper-";
const CURL: &str = "#!/bin/sh\necho \"$4\" >> \"$FAKE/fetched\"\n\
                    case \"$4\" in https://gitlab.com/*) cp \"$FAKE/served\" \"$3\" ;; \
                    *) echo \"curl: (6) Could not resolve host\" >&2; exit 6 ;; esac\n";

fn offline_github(root: &Path, served: &[u8]) -> PathBuf {
    let net = root.join("net");
    fs::create_dir_all(&net).expect("net");
    fs::write(net.join("served"), served).expect("served");
    fs::write(net.join("curl"), CURL).expect("curl");
    fs::set_permissions(net.join("curl"), fs::Permissions::from_mode(0o755)).expect("chmod");
    net
}

fn wrapper(root: &Path) -> (i32, String) {
    let path = format!(
        "{}:{}",
        root.join("net").display(),
        std::env::var("PATH").unwrap_or_default()
    );
    let out = Command::new(root.join(".gatekeeper/run"))
        .args(["check", "--pack", "core"])
        .env("XDG_CACHE_HOME", root.join("cache"))
        .env("PATH", path)
        .env("FAKE", root.join("net"))
        .output()
        .expect("wrapper runs");
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    (out.status.code().expect("code"), text)
}

#[test]
fn the_wrapper_runs_the_cached_binary_whose_sha256_the_pin_names() {
    let (root, bin, _) = consumer("wrapper-hit");
    fs::write(&bin, FAKE).expect("bin");
    fs::set_permissions(&bin, fs::Permissions::from_mode(0o755)).expect("chmod");
    let (code, out) = wrapper(&root);
    assert_eq!(code, 0, "{out}");
    assert_eq!(out.trim(), "pinned gatekeeper: check --pack core");
}

#[test]
fn the_wrapper_refuses_a_cached_binary_whose_sha256_differs() {
    let (root, bin, _) = consumer("wrapper-mismatch");
    fs::write(&bin, b"#!/bin/sh\necho tampered\n").expect("bin");
    fs::set_permissions(&bin, fs::Permissions::from_mode(0o755)).expect("chmod");
    let (code, out) = wrapper(&root);
    assert_eq!(code, 2, "{out}");
    assert!(out.contains("sha256 differs from [pin]: refused"), "{out}");
    assert!(!out.contains("tampered"), "{out}");
}

#[test]
fn the_wrapper_fetches_the_pinned_binary_from_gitlab_with_github_unreachable() {
    let (root, bin, _) = consumer("wrapper-fetch");
    let net = offline_github(&root, FAKE);
    let (code, out) = wrapper(&root);
    assert_eq!(code, 0, "{out}");
    assert!(
        out.contains("fetched gatekeeper 9.9.9 (sha256 ok)"),
        "{out}"
    );
    assert!(
        out.contains("pinned gatekeeper: check --pack core"),
        "{out}"
    );
    let fetched = fs::read_to_string(net.join("fetched")).expect("fetched");
    assert!(
        fetched.starts_with(URL) && fetched.lines().count() == 1,
        "{fetched}"
    );
    assert_eq!(fs::read(&bin).expect("cached"), FAKE);
}

#[test]
fn the_wrapper_fetches_a_version_up_to_1_10_from_the_old_release_project() {
    let (root, bin, _) = consumer_of("wrapper-fetch-old", "1.10.3");
    let net = offline_github(&root, FAKE);
    let (code, out) = wrapper(&root);
    assert_eq!(code, 0, "{out}");
    assert!(
        out.contains("fetched gatekeeper 1.10.3 (sha256 ok)"),
        "{out}"
    );
    let fetched = fs::read_to_string(net.join("fetched")).expect("fetched");
    assert!(
        fetched.starts_with(OLD_URL) && fetched.lines().count() == 1,
        "{fetched}"
    );
    assert_eq!(fs::read(&bin).expect("cached"), FAKE);
}

#[test]
fn the_wrapper_refuses_a_fetched_binary_whose_sha256_differs_and_caches_nothing() {
    let (root, bin, _) = consumer("wrapper-fetch-tampered");
    offline_github(&root, b"#!/bin/sh\necho tampered\n");
    let (code, out) = wrapper(&root);
    assert_eq!(code, 2, "{out}");
    assert!(
        out.contains("gatekeeper 9.9.9: sha256 differs from [pin]: refused"),
        "{out}"
    );
    assert!(!out.contains("tampered"), "{out}");
    assert!(!bin.exists() && !bin.with_extension("part").exists());
}

#[test]
fn the_wrapper_names_no_github_download_url() {
    let run = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packs/core/files/run");
    let text = fs::read_to_string(run).expect("wrapper");
    assert!(!text.contains("github"), "{text}");
}
