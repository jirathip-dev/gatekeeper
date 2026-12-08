use crate::support::{CONFIG, gk, repo};
use std::fs;

const LAW: &str =
    "about = \"L1: a law\"\nfix = \"keep it\"\nbudget_secs = 5\nrun = \"true\"\n\n[law]\n";

#[test]
fn list_marks_a_law_gate_law() {
    let root = repo(
        "law-list",
        CONFIG,
        &[("law-a", &format!("{LAW}holds = [\"proofs/*.rs\"]\n"))],
    );
    fs::create_dir_all(root.join("proofs")).expect("proofs");
    fs::write(root.join("proofs/a.rs"), "").expect("proof");
    let (code, out) = gk(&root, &["list"], &[]);
    assert_eq!(code, 0, "{out}");
    let line = out
        .lines()
        .find(|l| l.starts_with("local/law-a"))
        .expect("law row");
    assert!(line.ends_with("L1: a law  law"), "{line}");
    let (code, json) = gk(&root, &["list", "--json"], &[]);
    assert_eq!(code, 0, "{json}");
    assert!(json.contains("\"proofs/*.rs\""), "{json}");
}

#[test]
fn a_law_with_empty_holds_or_an_entry_matching_no_file_is_a_config_error() {
    for (name, holds, says) in [
        ("law-empty", "holds = []", "[law] needs `holds`"),
        (
            "law-no-match",
            "holds = [\"proofs/gone.rs\"]",
            "[law] holds `proofs/gone.rs`, which matches no file",
        ),
    ] {
        let root = repo(name, CONFIG, &[("law-a", &format!("{LAW}{holds}\n"))]);
        let (code, out) = gk(&root, &["list"], &[]);
        assert_eq!(code, 2, "{name}: {out}");
        assert!(out.contains(says), "{name}: {out}");
    }
}
