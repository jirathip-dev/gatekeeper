use crate::common::git;
use crate::support::{CONFIG, OK, gk, repo};
use std::fs;
use std::os::unix::fs::symlink;
use std::path::Path;

const SHRINK: &str = "about = \"shrink list\"\nfix = \"shrink it\"\nbudget_secs = 15\n\n[[step]]\ncheck = \"shrink-list\"\n";
const HEALTH: &str = "about = \"test health\"\nfix = \"fix it\"\nbudget_secs = 15\n\n[[step]]\ncheck = \"test-health\"\n";
const COUNT: &str = "\n[[shrink.count]]\nname = \"kinds\"\nrun = \"echo 8\"\n";

fn dangling(root: &Path, file: &str) {
    let path = root.join(file);
    fs::create_dir_all(path.parent().expect("parent")).expect("dir");
    symlink("not-checked-out/shared.toml", path).expect("link");
}

#[test]
fn a_gate_file_that_cannot_be_read_stops_the_run() {
    let root = repo("unread-gate", CONFIG, &[("c-ok", OK)]);
    assert_eq!(gk(&root, &["check"], &[]).0, 0);

    dangling(&root, ".gatekeeper/gates/red.toml");
    let (code, out) = gk(&root, &["check"], &[]);
    assert_eq!(code, 2, "{out}");
    assert!(out.contains("gates/red.toml: No such file"), "{out}");

    fs::remove_file(root.join(".gatekeeper/gates/red.toml")).expect("unlink");
    fs::create_dir(root.join(".gatekeeper/gates/red.toml")).expect("folder");
    let (code, out) = gk(&root, &["check"], &[]);
    assert_eq!(code, 2, "{out}");
    assert!(out.contains("gates/red.toml: "), "{out}");
}

#[test]
fn a_ceiling_file_that_cannot_be_read_fails_its_gate() {
    let config = format!("{CONFIG}{COUNT}");
    let root = repo("unread-ceiling", &config, &[("shrink-list", SHRINK)]);
    let dir = "ci/ratchet/shrink-kinds.d";
    fs::create_dir_all(root.join(dir)).expect("dir");
    fs::write(root.join(dir).join("2026-12-20-8.toml"), "ceiling = 8\n").expect("ceiling");
    let (code, out) = gk(&root, &["check"], &[]);
    assert_eq!(code, 0, "{out}");

    dangling(&root, &format!("{dir}/2026-12-21-5.toml"));
    let (code, out) = gk(&root, &["check"], &[]);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("2026-12-21-5.toml: No such file"), "{out}");
}

#[test]
fn a_flaky_entry_that_cannot_be_read_fails_test_health() {
    let root = repo("unread-flaky", CONFIG, &[("test-health", HEALTH)]);
    fs::create_dir_all(root.join("src")).expect("src");
    fs::write(root.join("src/lib.rs"), "fn a() {}\n").expect("lib");
    git(&root, &["init", "-q"]);
    git(&root, &["add", "-A"]);
    assert_eq!(gk(&root, &["baseline", "local/test-health"], &[]).0, 0);
    let (code, out) = gk(&root, &["check"], &[]);
    assert_eq!(code, 0, "{out}");

    dangling(&root, "ci/tests/flaky.d/demo.toml");
    let (code, out) = gk(&root, &["check"], &[]);
    assert_eq!(code, 1, "{out}");
    assert!(
        out.contains("flaky.d/demo.toml: no flaky entry: No such file"),
        "{out}"
    );
}
