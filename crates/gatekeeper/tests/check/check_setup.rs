use crate::support::{gk, repo};
use serde_json::Value;
use std::fs;
use std::path::PathBuf;

const RUST: &str = "packs = [\"rust\"]\nintegration = \"main\"\npin = \"checkout\"\n\n[rust.proptest]\npaths = [\"src/**\"]\n";
const MUTANTS: &str = "\n[rust.mutants]\npaths = [\"src/**\"]\n";
const COVERAGE: &str = "about = \"coverage\"\nfix = \"cover it\"\nbudget_secs = 5\nwhen = \"nightly\"\nneeds = [\"coverage\"]\nrun = \"true\"\n\n[coverage]\ntool = \"llvm-cov\"\nsummary = \"target/cov.json\"\n";
const LAW: &str = "about = \"L1: a law\"\nfix = \"keep it\"\nbudget_secs = 5\nrun = \"true\"\n\n[law]\nholds = [\"src/lib.rs\"]\n";
const BENCH: &str = "about = \"bench\"\nfix = \"make it fast\"\nbudget_secs = 5\nwhen = \"nightly\"\nneeds = [\"quiet-host\"]\nrun = \"true\"\n";

fn rust_repo(name: &str, config: &str) -> PathBuf {
    let gates = [("coverage", COVERAGE), ("law-a", LAW), ("bench", BENCH)];
    let root = repo(name, config, &gates);
    fs::create_dir_all(root.join("src")).expect("src");
    fs::write(root.join("src/lib.rs"), "").expect("lib");
    fs::write(root.join("Cargo.toml"), "[package]\nname = \"a\"\n").expect("manifest");
    root
}

fn gaps(out: &str) -> Vec<Value> {
    let lines = out.lines().map(|l| serde_json::from_str(l).expect(l));
    lines.collect()
}

#[test]
fn setup_json_prints_nothing_for_a_fully_set_up_repo() {
    let root = rust_repo("setup-full", &format!("{RUST}{MUTANTS}"));
    let (code, out) = gk(&root, &["setup", "--json"], &[]);
    assert_eq!((code, out.as_str()), (0, ""));
}

#[test]
fn setup_json_names_the_one_recipe_a_repo_misses_as_a_repo_gap() {
    let root = rust_repo("setup-no-mutants", RUST);
    let (code, out) = gk(&root, &["setup", "--json"], &[]);
    assert_eq!(code, 0, "{out}");
    let gaps = gaps(&out);
    assert_eq!(gaps.len(), 1, "{out}");
    assert_eq!(gaps[0]["gap"], "rust/mutants", "{out}");
    assert_eq!(gaps[0]["scope"], "repo", "{out}");
    assert!(
        gaps[0]["what"].as_str().is_some_and(|w| !w.is_empty()),
        "{out}"
    );
    let fix = gaps[0]["fix"].as_str().unwrap_or_default();
    assert!(fix.contains("[rust.mutants]"), "{out}");
}

#[test]
fn setup_json_names_a_language_gatekeeper_has_no_pack_for_as_one_tool_gap() {
    let config = "packs = []\nintegration = \"main\"\npin = \"checkout\"\n";
    let root = repo("setup-go", config, &[("bench", BENCH)]);
    fs::write(root.join("go.mod"), "module a\n").expect("go.mod");
    let (code, out) = gk(&root, &["setup", "--json"], &[]);
    assert_eq!(code, 0, "{out}");
    let gaps = gaps(&out);
    assert_eq!(gaps.len(), 1, "{out}");
    assert_eq!(gaps[0]["gap"], "go/pack", "{out}");
    assert_eq!(gaps[0]["scope"], "tool", "{out}");
}

#[test]
fn setup_json_prints_nothing_in_a_repo_that_does_not_use_gatekeeper() {
    let root = repo("setup-unused", "", &[]);
    fs::remove_dir_all(root.join(".gatekeeper")).expect("no gatekeeper");
    fs::write(root.join("Cargo.toml"), "[package]\nname = \"a\"\n").expect("manifest");
    let (code, out) = gk(&root, &["setup", "--json"], &[]);
    assert_eq!((code, out.as_str()), (0, ""));
}

#[test]
fn bug_381_setup_json_asks_no_benchmark_of_a_repo_with_no_app() {
    let config = "packs = []\nintegration = \"main\"\npin = \"checkout\"\n";
    let root = repo("setup-no-app", config, &[]);
    let (code, out) = gk(&root, &["setup", "--json"], &[]);
    assert_eq!((code, out.as_str()), (0, ""));
}

#[test]
fn setup_json_asks_a_benchmark_of_a_repo_with_an_app() {
    let config = "packs = []\nintegration = \"main\"\npin = \"checkout\"\n";
    let root = repo("setup-go-no-bench", config, &[]);
    fs::write(root.join("go.mod"), "module a\n").expect("go.mod");
    let (code, out) = gk(&root, &["setup", "--json"], &[]);
    assert_eq!(code, 0, "{out}");
    let names: Vec<_> = gaps(&out).iter().map(|g| g["gap"].clone()).collect();
    assert_eq!(names, ["go/pack", "bench"], "{out}");
}
