use crate::support::{Root, gk, repo};
use std::fs;
use std::os::unix::fs::PermissionsExt as _;
use std::path::PathBuf;

const RUST: &str = "packs = [\"rust\"]\nintegration = \"staging\"\npin = \"checkout\"\n";
const OWN_TEST: &str =
    "about = \"tests\"\nfix = \"none\"\nbudget_secs = 5\nrun = \"cargo test --workspace\"\n";

const TEST_RUNNER: [&str; 3] = ["check", "--gate", "rust/test-runner"];
const DOC: &str =
    "crate a: its doc comments hold a Rust code block and no gate runs cargo test --doc";

fn baselined_test_runner_repo(name: &str) -> (Root, PathBuf) {
    let no_doc = OWN_TEST.replace("cargo test --workspace", "true");
    let root = repo(name, RUST, &[("test", OWN_TEST), ("doctest", &no_doc)]);
    fs::write(root.join("Cargo.toml"), "[package]\nname = \"a\"\n").expect("manifest");
    fs::create_dir_all(root.join("src")).expect("src");
    fs::write(
        root.join("src/lib.rs"),
        "/// ```\n/// a::f();\n/// ```\npub fn f() {}\n",
    )
    .expect("lib");
    let plain = ".gatekeeper/gates/test.toml: runs cargo test without --doc";
    let (code, out) = gk(&root, &TEST_RUNNER, &[]);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains(plain) && out.contains(DOC), "{out}");

    let (code, out) = gk(&root, &["baseline", "rust/test-runner"], &[]);
    assert_eq!(code, 0, "{out}");
    let file = root.join(".gatekeeper/baseline/rust-test-runner.txt");
    assert_eq!(
        fs::read_to_string(&file).expect("listed").lines().count(),
        2
    );
    let (code, out) = gk(&root, &TEST_RUNNER, &[]);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("2 listed"), "{out}");
    (root, file)
}

#[test]
fn test_runner_baseline_lists_todays_findings_and_fails_a_new_one() {
    let (root, _) = baselined_test_runner_repo("test-runner-new");
    let unit = root.join(".gatekeeper/gates/unit.toml");
    fs::write(&unit, OWN_TEST.replace("--workspace", "-p a")).expect("unit gate");
    let (code, out) = gk(&root, &TEST_RUNNER, &[]);
    assert_eq!(code, 1, "{out}");
    assert!(
        out.contains(".gatekeeper/gates/unit.toml: runs cargo test without --doc"),
        "{out}"
    );
}

#[test]
fn test_runner_baseline_entry_drops_once_fixed() {
    let (root, file) = baselined_test_runner_repo("test-runner-fixed");
    let nextest = OWN_TEST.replace("cargo test", "cargo nextest run");
    fs::write(root.join(".gatekeeper/gates/test.toml"), nextest).expect("on nextest");
    let (code, out) = gk(&root, &TEST_RUNNER, &[]);
    assert_eq!(code, 1, "{out}");
    assert!(
        out.contains("stale: shrink the baseline (./.gatekeeper/run baseline rust/test-runner)"),
        "{out}"
    );
    let (code, out) = gk(&root, &["baseline", "rust/test-runner"], &[]);
    assert_eq!(code, 0, "{out}");
    assert_eq!(
        fs::read_to_string(&file).expect("listed").trim(),
        DOC.to_owned()
            + ": drop the repo's own doctest gate for the pack's rust/doctest, or run cargo test --doc --workspace in a gate"
    );
    assert_eq!(gk(&root, &TEST_RUNNER, &[]).0, 0);

    fs::remove_file(root.join(".gatekeeper/gates/doctest.toml")).expect("pack doctest gate");
    let (code, out) = gk(&root, &TEST_RUNNER, &[]);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("stale: shrink the baseline"), "{out}");
    let (code, out) = gk(&root, &["baseline", "rust/test-runner"], &[]);
    assert_eq!(code, 0, "{out}");
    assert!(!file.exists());
    assert_eq!(gk(&root, &TEST_RUNNER, &[]).0, 0);
}

#[test]
fn an_unreadable_folder_hides_only_its_own_tests() {
    let no_test = OWN_TEST.replace("cargo test --workspace", "true");
    let root = repo("test-runner-unreadable", RUST, &[("test", &no_test)]);
    fs::write(root.join("Cargo.toml"), "[package]\nname = \"a\"\n").expect("manifest");
    let locked = root.join("src/locked");
    fs::create_dir_all(&locked).expect("src");
    fs::write(root.join("src/lib.rs"), "#[test]\nfn t() {}\n").expect("lib");
    let mode = |m| fs::set_permissions(&locked, fs::Permissions::from_mode(m)).expect("chmod");
    mode(0o000);
    let (code, out) = gk(&root, &TEST_RUNNER, &[]);
    mode(0o755);
    assert_eq!(code, 1, "{out}");
    assert!(
        out.contains("has tests and no gate runs cargo nextest run"),
        "{out}"
    );
}
