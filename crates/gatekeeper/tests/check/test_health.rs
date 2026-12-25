use crate::support;
use crate::support::{Root, folder, git, write};
use std::fs;
use std::path::Path;

const CONFIG: &str = "packs = [\"core\"]\nintegration = \"staging\"\npin = \"checkout\"\n";

fn repo(name: &str, config: &str) -> Root {
    let root = folder(name);
    write(&root, ".gatekeeper/config.toml", config);
    write(&root, "src/lib.rs", &"fn a() {}\n".repeat(10));
    write(&root, "tests/t.rs", &"fn t() {}\n".repeat(12));
    git(&root, &["init", "-q"]);
    git(&root, &["add", "-A"]);
    root
}

fn gk(root: &Root, args: &[&str]) -> (i32, String) {
    support::gk(root, args, &[("GATEKEEPER_TODAY", "2026-12-09")])
}

fn ceilings(root: &Path) -> Vec<String> {
    let dir = fs::read_dir(root.join("ci/tests/ratio.d")).expect("ratio.d");
    let mut names: Vec<String> = dir
        .map(|e| e.expect("entry").file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

#[test]
fn baseline_writes_the_first_ceiling_then_only_a_lower_one() {
    let root = repo("test-health-baseline", CONFIG);
    let check = ["check", "--gate", "core/test-health"];
    let (code, out) = gk(&root, &check);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("no ceiling in ci/tests/ratio.d"), "{out}");
    let (code, out) = gk(&root, &["baseline", "core/test-health"]);
    assert_eq!(code, 0, "{out}");
    assert!(
        out.contains("ci/tests/ratio.d/2026-12-09-120.toml: ceiling 1.20 (the first)"),
        "{out}"
    );
    let text = fs::read_to_string(root.join("ci/tests/ratio.d/2026-12-09-120.toml"));
    assert_eq!(text.expect("ceiling"), "ceiling = 1.20\n");
    let (code, out) = gk(&root, &["baseline", "core/test-health"]);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("nothing written"), "{out}");
    assert_eq!(ceilings(&root), ["2026-12-09-120.toml"]);
    git(&root, &["add", "-A"]);
    let (code, out) = gk(&root, &check);
    assert_eq!(code, 0, "{out}");
    assert!(
        out.contains("tests 12 / src 10 lines: ratio 1.20, ceiling 1.20"),
        "{out}"
    );
    write(&root, "tests/t.rs", &"fn t() {}\n".repeat(5));
    let (code, out) = gk(&root, &check);
    assert_eq!(code, 1, "{out}");
    assert!(
        out.contains("ratio 0.50 is a step under the ceiling 1.20"),
        "{out}"
    );
    let (code, out) = gk(&root, &["baseline", "core/test-health"]);
    assert_eq!(code, 0, "{out}");
    assert!(
        out.contains("2026-12-09-100.toml: ceiling 1.00 (was 1.20)"),
        "{out}"
    );
    git(&root, &["add", "-A"]);
    let (code, out) = gk(&root, &check);
    assert_eq!(code, 0, "{out}");
}

#[test]
fn bug_429_a_written_ceiling_holds_its_own_lines_with_no_src_line() {
    let root = repo("test-health-no-src", CONFIG);
    fs::remove_file(root.join("src/lib.rs")).expect("no src");
    write(&root, "tests/t.rs", "fn a() {}\nfn b() {}\n");
    git(&root, &["add", "-A"]);
    let (code, out) = gk(&root, &["baseline", "core/test-health"]);
    assert_eq!(code, 0, "{out}");
    assert_eq!(ceilings(&root), ["2026-12-09-200.toml"]);
    git(&root, &["add", "-A"]);
    let check = ["check", "--gate", "core/test-health"];
    let (code, out) = gk(&root, &check);
    assert_eq!(code, 0, "{out}");
    assert!(
        out.contains("tests 2 / src 0 lines: ratio 2.00, ceiling 2.00"),
        "{out}"
    );
    write(&root, "tests/t.rs", &"fn t() {}\n".repeat(3));
    let (code, out) = gk(&root, &check);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("ratio 3.00 is over the ceiling 2.00"), "{out}");
}

#[test]
fn a_zero_budget_or_a_soak_glob_outside_tests_is_a_config_error() {
    for (tests, want) in [
        ("budget_secs = 0", "[tests] budget_secs is at least 1"),
        (
            "soak = [\"crates/*/src/**\"]",
            "[tests] soak `crates/*/src/**` can match a Rust file outside a tests/ folder",
        ),
    ] {
        let root = repo(
            "test-health-config",
            &format!("{CONFIG}\n[tests]\n{tests}\n"),
        );
        let (code, out) = gk(&root, &["check", "--gate", "core/test-health"]);
        assert_eq!(code, 2, "{out}");
        assert!(out.contains(want), "{out}");
    }
}

#[test]
fn baseline_lists_the_sleeps_then_only_shrinks() {
    const HIT: &str = concat!("thread::", "sleep(");
    let root = repo("test-sleeps-baseline", CONFIG);
    let sleep = format!("    std::{HIT}std::time::Duration::ZERO);\n");
    let wait = |n: usize| format!("#[test]\nfn w() {{\n{}}}\n", sleep.repeat(n));
    let check = ["check", "--gate", "core/test-sleeps"];
    let baseline = ["baseline", "core/test-sleeps"];
    let listed =
        |root: &Path| fs::read_to_string(root.join(".gatekeeper/baseline/core-test-sleeps.txt"));
    write(&root, "tests/w.rs", &wait(2));
    git(&root, &["add", "-A"]);
    let (code, out) = gk(&root, &check);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains(&format!("tests/w.rs: {HIT} #2")), "{out}");
    let (code, out) = gk(&root, &baseline);
    assert_eq!(code, 0, "{out}");
    let two = format!("tests/w.rs: {HIT} #1\ntests/w.rs: {HIT} #2\n");
    assert_eq!(listed(&root).expect("list"), two);
    git(&root, &["add", "-A"]);
    let (code, out) = gk(&root, &check);
    assert_eq!(code, 0, "{out}");
    write(&root, "tests/w.rs", &wait(3));
    let (code, out) = gk(&root, &baseline);
    assert_eq!(code, 1, "{out}");
    assert!(
        out.contains(&format!("new   tests/w.rs: {HIT} #3")),
        "{out}"
    );
    assert_eq!(listed(&root).expect("list"), two);
    write(&root, "tests/w.rs", &wait(1));
    let (code, out) = gk(&root, &check);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("stale: shrink the baseline"), "{out}");
    let (code, out) = gk(&root, &baseline);
    assert_eq!(code, 0, "{out}");
    assert_eq!(
        listed(&root).expect("list"),
        format!("tests/w.rs: {HIT} #1\n")
    );
    git(&root, &["add", "-A"]);
    let (code, out) = gk(&root, &check);
    assert_eq!(code, 0, "{out}");
}
