mod bugs;
mod checkouts;
mod mutants;
mod release;
mod rustc;
mod tools;

use crate::common;
use crate::support::sha256;
use std::fs;
use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::process::Command;

const FAKE: &[u8] = b"#!/bin/sh\necho \"pinned gatekeeper: $*\"\n";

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

const URL: &str = "https://github.com/jirathip-dev/gatekeeper/releases/download/v9.9.9/gatekeeper-";
const CURL: &str = "#!/bin/sh\necho \"$4\" >> \"$FAKE/fetched\"\n\
                    case \"$4\" in https://github.com/jirathip-dev/gatekeeper/releases/download/*) cp \"$FAKE/served\" \"$3\" ;; \
                    *) echo \"curl: (6) Could not resolve host\" >&2; exit 6 ;; esac\n";

fn github_only(root: &Path, served: &[u8]) -> PathBuf {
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
fn the_wrapper_fetches_the_pinned_binary_from_its_github_release_with_gitlab_unreachable() {
    let (root, bin, _) = consumer("wrapper-fetch");
    let net = github_only(&root, FAKE);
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
fn the_wrapper_refuses_a_fetched_binary_whose_sha256_differs_and_caches_nothing() {
    let (root, bin, _) = consumer("wrapper-fetch-tampered");
    github_only(&root, b"#!/bin/sh\necho tampered\n");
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
fn the_wrapper_names_no_gitlab_download_url() {
    let run = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packs/core/files/run");
    let text = fs::read_to_string(run).expect("wrapper");
    assert!(!text.contains("gitlab"), "{text}");
}

const FAKE_CARGO: &str = "#!/bin/sh\n\
    echo build >> \"$FAKE/builds\"\n\
    read -r ver < crates/ver || :\n\
    td=${CARGO_TARGET_DIR:-target}\n\
    [ -d \"$td/debug\" ] || mkdir -p \"$td/debug\"\n\
    printf '#!/bin/sh\\necho \"checkout %s: $*\"\\n' \"$ver\" > \"$td/debug/gatekeeper\"\n\
    [ -x \"$td/debug/gatekeeper\" ] || chmod +x \"$td/debug/gatekeeper\"\n";
const FAKE_SHA: &str = "#!/bin/sh\nexec cksum\n";

const FAKE_RUSTC: &str = "#!/bin/sh\necho 'rustc 1.99.0 (fake)'\necho 'host: test'\n";

fn checkout_repo(name: &str) -> (PathBuf, PathBuf, PathBuf) {
    let base = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    if base.exists() {
        fs::remove_dir_all(&base).expect("clean");
    }
    let repo = base.join("repo");
    let tools = base.join("tools");
    let cache = base.join("cache");
    for d in [".gatekeeper", "crates", "packs", "docs"] {
        fs::create_dir_all(repo.join(d)).expect("dir");
    }
    fs::create_dir_all(&tools).expect("tools");
    let run = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packs/core/files/run");
    fs::copy(run, repo.join(".gatekeeper/run")).expect("wrapper");
    fs::write(
        repo.join(".gatekeeper/config.toml"),
        "packs = [\"core\"]\nintegration = \"staging\"\npin = \"checkout\"\n",
    )
    .expect("config");
    for (p, s) in [
        (".gitignore", "target*/\npacks/ignored.lock\n"),
        ("Cargo.toml", "[workspace]\n"),
        ("Cargo.lock", "v1\n"),
        ("crates/ver", "v1"),
        ("packs/p", "p1"),
        ("release.pub", "k1"),
        ("release-backup.pub", "k2"),
        ("docs/note.md", "hello\n"),
    ] {
        fs::write(repo.join(p), s).expect(p);
    }
    common::git(&repo, &["init", "-q"]);
    common::git(&repo, &["add", "."]);
    common::git(&repo, &["commit", "-q", "-m", "init"]);
    for (bin, body) in [
        ("cargo", FAKE_CARGO),
        ("rustc", FAKE_RUSTC),
        ("sha256sum", FAKE_SHA),
    ] {
        let p = tools.join(bin);
        fs::write(&p, body).expect(bin);
        fs::set_permissions(&p, fs::Permissions::from_mode(0o755)).expect("chmod");
    }
    (repo, tools, cache)
}

fn run_checkout(repo: &Path, tools: &Path, cache: &Path) -> (i32, String) {
    run_checkout_env(repo, tools, cache, &[])
}

fn run_checkout_env(
    repo: &Path,
    tools: &Path,
    cache: &Path,
    envs: &[(&str, &str)],
) -> (i32, String) {
    let path = format!(
        "{}:{}",
        tools.display(),
        std::env::var("PATH").unwrap_or_default()
    );
    let mut cmd = Command::new(repo.join(".gatekeeper/run"));
    cmd.args(["setup", "--json"])
        .env("XDG_CACHE_HOME", cache)
        .env("PATH", path)
        .env("FAKE", tools)
        .env("GATEKEEPER_JOB_START", "0")
        .env_remove("CARGO_TARGET_DIR")
        .env_remove("GATEKEEPER_BUILD")
        .env_remove("RUSTFLAGS")
        .env_remove("CARGO_ENCODED_RUSTFLAGS")
        .env_remove("CARGO_BUILD_RUSTFLAGS")
        .env_remove("RUSTC")
        .env_remove("RUSTC_WRAPPER")
        .env_remove("RUSTC_WORKSPACE_WRAPPER");
    for (k, v) in envs {
        cmd.env(k, v);
    }
    let out = cmd.output().expect("wrapper runs");
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    (out.status.code().expect("code"), text)
}

fn build_count(tools: &Path) -> usize {
    fs::read_to_string(tools.join("builds")).map_or(0, |s| s.lines().count())
}

#[test]
fn the_wrapper_caches_a_clean_checkout_build_across_worktrees() {
    let (repo, tools, cache) = checkout_repo("wrapper-checkout-hit");
    let (code, out) = run_checkout(&repo, &tools, &cache);
    assert_eq!((code, out.trim()), (0, "checkout v1: setup --json"));
    assert_eq!(build_count(&tools), 1);

    let wt = repo.with_file_name("wt");
    common::git(
        &repo,
        &[
            "worktree",
            "add",
            "-q",
            "--detach",
            wt.to_str().expect("utf8"),
        ],
    );
    let (code, out) = run_checkout(&wt, &tools, &cache);
    assert_eq!((code, out.trim()), (0, "checkout v1: setup --json"));
    assert_eq!(build_count(&tools), 1);
    assert!(!wt.join("target").exists());

    fs::write(wt.join("docs/note.md"), "edited docs\n").expect("docs");
    let (code, out) = run_checkout(&wt, &tools, &cache);
    assert_eq!((code, out.trim()), (0, "checkout v1: setup --json"));
    assert_eq!(build_count(&tools), 1);
}

#[test]
fn the_wrapper_names_the_checkout_it_built_from() {
    let (repo, tools, cache) = checkout_repo("wrapper-checkout-names");
    let body = FAKE_CARGO.replace("$*", "$GATEKEEPER_CHECKOUT");
    fs::write(tools.join("cargo"), body).expect("cargo");
    let want = format!("checkout v1: {}", repo.display());
    let inherited = [("GATEKEEPER_CHECKOUT", "/elsewhere")];
    for _ in ["built", "cached"] {
        let (code, out) = run_checkout_env(&repo, &tools, &cache, &inherited);
        assert_eq!((code, out.trim()), (0, want.as_str()));
        assert_eq!(build_count(&tools), 1);
    }
}

#[test]
fn the_wrapper_rebuilds_when_checkout_sources_are_dirty_or_changed() {
    let (repo, tools, cache) = checkout_repo("wrapper-checkout-dirty");
    let (code, out) = run_checkout(&repo, &tools, &cache);
    assert_eq!((code, out.trim()), (0, "checkout v1: setup --json"));
    assert_eq!(build_count(&tools), 1);

    fs::write(repo.join("crates/ver"), "v2").expect("edit");
    let (code, out) = run_checkout(&repo, &tools, &cache);
    assert_eq!((code, out.trim()), (0, "checkout v2: setup --json"));
    assert_eq!(build_count(&tools), 2);

    fs::write(repo.join("crates/ver"), "v1").expect("revert");
    fs::write(repo.join("crates/untracked"), "u").expect("untracked");
    let (code, out) = run_checkout(&repo, &tools, &cache);
    assert_eq!((code, out.trim()), (0, "checkout v1: setup --json"));
    assert_eq!(build_count(&tools), 3);

    fs::remove_file(repo.join("crates/untracked")).expect("rm");
    fs::write(repo.join("crates/ver"), "v3").expect("edit");
    common::git(&repo, &["add", "crates/ver"]);
    common::git(&repo, &["commit", "-q", "-m", "v3"]);
    let (code, out) = run_checkout(&repo, &tools, &cache);
    assert_eq!((code, out.trim()), (0, "checkout v3: setup --json"));
    assert_eq!(build_count(&tools), 4);

    let wt = repo.with_file_name("wt");
    common::git(
        &repo,
        &[
            "worktree",
            "add",
            "-q",
            "--detach",
            wt.to_str().expect("utf8"),
        ],
    );
    let (code, out) = run_checkout(&wt, &tools, &cache);
    assert_eq!((code, out.trim()), (0, "checkout v3: setup --json"));
    assert_eq!(build_count(&tools), 4);
}

#[test]
fn the_wrapper_rebuilds_when_ignored_files_exist_under_packs() {
    let (repo, tools, cache) = checkout_repo("wrapper-checkout-ignored");
    let (code, out) = run_checkout(&repo, &tools, &cache);
    assert_eq!((code, out.trim()), (0, "checkout v1: setup --json"));
    assert_eq!(build_count(&tools), 1);

    fs::create_dir_all(repo.join("packs/a/target")).expect("ignored dir");
    fs::write(repo.join("packs/a/target/junk"), "x").expect("ignored file");
    let (code, out) = run_checkout(&repo, &tools, &cache);
    assert_eq!((code, out.trim()), (0, "checkout v1: setup --json"));
    assert_eq!(build_count(&tools), 2);

    fs::remove_dir_all(repo.join("packs/a")).expect("rm ignored dir");
    fs::write(repo.join("packs/ignored.lock"), "x").expect("ignored lock");
    let (code, out) = run_checkout(&repo, &tools, &cache);
    assert_eq!((code, out.trim()), (0, "checkout v1: setup --json"));
    assert_eq!(build_count(&tools), 3);

    fs::remove_file(repo.join("packs/ignored.lock")).expect("rm ignored lock");
    let (code, out) = run_checkout(&repo, &tools, &cache);
    assert_eq!((code, out.trim()), (0, "checkout v1: setup --json"));
    assert_eq!(build_count(&tools), 3);
}

#[test]
fn the_wrapper_skips_cache_for_build_env_and_rekeys_on_rustc_change() {
    let (repo, tools, cache) = checkout_repo("wrapper-checkout-env-rustc");
    let (code, out) = run_checkout(&repo, &tools, &cache);
    assert_eq!((code, out.trim()), (0, "checkout v1: setup --json"));
    assert_eq!(build_count(&tools), 1);

    for (i, pair) in [
        ("GATEKEEPER_BUILD", "dev"),
        ("RUSTFLAGS", "-Cdebuginfo=0"),
        ("CARGO_BUILD_RUSTFLAGS", "-Cdebuginfo=0"),
        ("RUSTC", "rustc"),
        ("RUSTC_WRAPPER", "sccache"),
        ("RUSTC_WORKSPACE_WRAPPER", "sccache"),
    ]
    .into_iter()
    .enumerate()
    {
        let (code, out) = run_checkout_env(&repo, &tools, &cache, &[pair]);
        assert_eq!((code, out.trim()), (0, "checkout v1: setup --json"));
        assert_eq!(build_count(&tools), i + 2);
    }

    let (code, out) = run_checkout(&repo, &tools, &cache);
    assert_eq!((code, out.trim()), (0, "checkout v1: setup --json"));
    assert_eq!(build_count(&tools), 7);

    let rustc = tools.join("rustc");
    fs::write(
        &rustc,
        "#!/bin/sh\necho 'rustc 1.100.0 (fake)'\necho 'host: test'\n",
    )
    .expect("rustc");
    let (code, out) = run_checkout(&repo, &tools, &cache);
    assert_eq!((code, out.trim()), (0, "checkout v1: setup --json"));
    assert_eq!(build_count(&tools), 8);

    let (code, out) = run_checkout(&repo, &tools, &cache);
    assert_eq!((code, out.trim()), (0, "checkout v1: setup --json"));
    assert_eq!(build_count(&tools), 8);

    fs::write(&rustc, FAKE_RUSTC).expect("rustc restore");
    let (code, out) = run_checkout(&repo, &tools, &cache);
    assert_eq!((code, out.trim()), (0, "checkout v1: setup --json"));
    assert_eq!(build_count(&tools), 8);
}

fn write_once_cargo(tools: &Path, once: &str) {
    let body = format!(
        "#!/bin/sh\n\
         echo build >> \"$FAKE/builds\"\n\
         if [ ! -f \"$FAKE/once\" ]; then\n\
             touch \"$FAKE/once\"\n\
             {once}\n\
         fi\n\
         read -r ver < crates/ver || :\n\
         mkdir -p target/debug\n\
         printf '#!/bin/sh\\necho \"checkout %s: $*\"\\n' \"$ver\" > target/debug/gatekeeper\n\
         chmod +x target/debug/gatekeeper\n"
    );
    let cargo = tools.join("cargo");
    fs::write(&cargo, body).expect("cargo");
    fs::set_permissions(&cargo, fs::Permissions::from_mode(0o755)).expect("chmod");
}

#[test]
fn the_wrapper_does_not_cache_when_sources_change_during_build() {
    let (repo, tools, cache) = checkout_repo("wrapper-checkout-mid-build-edit");
    write_once_cargo(&tools, "printf v2 > crates/ver");

    let (code, out) = run_checkout(&repo, &tools, &cache);
    assert_eq!((code, out.trim()), (0, "checkout v2: setup --json"));
    assert_eq!(build_count(&tools), 1);

    fs::write(repo.join("crates/ver"), "v1").expect("revert");
    let (code, out) = run_checkout(&repo, &tools, &cache);
    assert_eq!((code, out.trim()), (0, "checkout v1: setup --json"));
    assert_eq!(build_count(&tools), 2);

    let (code, out) = run_checkout(&repo, &tools, &cache);
    assert_eq!((code, out.trim()), (0, "checkout v1: setup --json"));
    assert_eq!(build_count(&tools), 2);
}

#[test]
fn the_wrapper_does_not_cache_when_head_moves_during_build() {
    let (repo, tools, cache) = checkout_repo("wrapper-checkout-mid-build-commit");
    write_once_cargo(
        &tools,
        "printf v2 > crates/ver && git add crates/ver && \
         git -c user.name=t -c user.email=t@localhost -c commit.gpgsign=false commit -q -m v2",
    );

    let (code, out) = run_checkout(&repo, &tools, &cache);
    assert_eq!((code, out.trim()), (0, "checkout v2: setup --json"));
    assert_eq!(build_count(&tools), 1);

    common::git(&repo, &["checkout", "-q", "HEAD~1"]);
    let (code, out) = run_checkout(&repo, &tools, &cache);
    assert_eq!((code, out.trim()), (0, "checkout v1: setup --json"));
    assert_eq!(build_count(&tools), 2);
}

#[test]
fn the_wrapper_does_not_store_to_cache_when_cargo_target_dir_is_set() {
    let (repo, tools, cache) = checkout_repo("wrapper-checkout-target-dir");
    let shared_target = repo.with_file_name("shared-target");
    let td = shared_target.to_str().expect("utf8");

    let (code, out) = run_checkout_env(&repo, &tools, &cache, &[("CARGO_TARGET_DIR", td)]);
    assert_eq!((code, out.trim()), (0, "checkout v1: setup --json"));
    assert_eq!(build_count(&tools), 1);
    assert!(!cache.join("gatekeeper/checkout").exists());

    let (code, out) = run_checkout(&repo, &tools, &cache);
    assert_eq!((code, out.trim()), (0, "checkout v1: setup --json"));
    assert_eq!(build_count(&tools), 2);

    let (code, out) = run_checkout_env(&repo, &tools, &cache, &[("CARGO_TARGET_DIR", td)]);
    assert_eq!((code, out.trim()), (0, "checkout v1: setup --json"));
    assert_eq!(build_count(&tools), 2);
}

#[test]
fn the_wrapper_prunes_checkout_cache_to_eight_newest_entries() {
    let (repo, tools, cache) = checkout_repo("wrapper-checkout-prune");
    let checkout_cache = cache.join("gatekeeper/checkout");
    fs::create_dir_all(&checkout_cache).expect("checkout cache");
    for i in 1..=9 {
        let dir = checkout_cache.join(format!("old-{i:02}"));
        fs::create_dir_all(&dir).expect("old dir");
        let stamp = format!("2020010100{i:02}");
        let status = Command::new("touch")
            .args(["-t", &stamp])
            .arg(&dir)
            .status()
            .expect("touch");
        assert!(status.success());
    }

    let (code, out) = run_checkout(&repo, &tools, &cache);
    assert_eq!((code, out.trim()), (0, "checkout v1: setup --json"));
    assert_eq!(build_count(&tools), 1);

    let mut entries: Vec<String> = fs::read_dir(&checkout_cache)
        .expect("read cache")
        .map(|e| e.expect("entry").file_name().to_string_lossy().into_owned())
        .collect();
    entries.sort();
    assert_eq!(entries.len(), 8, "{entries:?}");
    assert!(!entries.iter().any(|e| e == "old-01" || e == "old-02"));
    for i in 3..=9 {
        let name = format!("old-{i:02}");
        assert!(
            entries.iter().any(|e| e == &name),
            "missing {name}: {entries:?}"
        );
    }
}
