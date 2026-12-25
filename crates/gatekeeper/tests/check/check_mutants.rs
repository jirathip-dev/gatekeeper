use crate::shell::{Fake, TIMEOUT};
use crate::support::{Root, gk_with, repo};
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

const ON: &str = "packs = [\"rust\"]\nintegration = \"main\"\npin = \"checkout\"\n\n[rust.mutants]\npaths = [\"src/**\"]\ncap_secs = 1\n";
const ADD: &str = "src/lib.rs:3:7: replace + with - in add";
const ZERO: &str = "src/lib.rs:3:5: replace add -> u32 with 0";
const EAT: &str = "src/lib.rs:9:11: replace < with <= in eat";

const CARGO: [(&str, Fake); 1] = [("cargo", mutants)];

fn mutants(args: &[String], cwd: &Path, env: &BTreeMap<String, String>) -> (i32, String) {
    assert_eq!(args[0], "mutants");
    if args[1] == "--version" {
        return (0, "cargo-mutants 27.1.0\n".into());
    }
    let out = args.iter().skip_while(|a| *a != "--output").nth(1);
    let lists = Path::new(out.expect("--output")).join("mutants.out");
    fs::create_dir_all(&lists).expect("lists");
    let missed = fs::read_to_string(cwd.join("fake/missed.txt")).expect("missed");
    fs::write(lists.join("missed.txt"), &missed).expect("missed");
    let code = match (env.contains_key("FAKE_SLOW"), missed.is_empty()) {
        (true, _) => TIMEOUT,
        (false, true) => 0,
        (false, false) => 2,
    };
    (code, String::new())
}

fn gk(root: &Root, args: &[&str], env: &[(&str, &str)]) -> (i32, String) {
    gk_with(root, args, env, &CARGO)
}

fn missed(root: &Path, lines: &[&str]) {
    fs::create_dir_all(root.join("fake")).expect("fake dir");
    let text = lines.iter().fold(String::new(), |t, l| t + l + "\n");
    fs::write(root.join("fake/missed.txt"), text).expect("missed");
}

#[test]
fn baseline_lists_every_survivor_first_then_only_drops_killed_ones_and_refuses_an_unfinished_run() {
    let root = repo("mutants-baseline", ON, &[]);
    let file = root.join(".gatekeeper/baseline/rust-mutants.txt");
    missed(&root, &[ADD, ZERO]);
    let (code, out) = gk(&root, &["baseline", "rust/mutants"], &[]);
    assert_eq!(code, 0, "{out}");
    let both = "src/lib.rs: replace + with - in add\nsrc/lib.rs: replace add -> u32 with 0\n";
    assert_eq!(fs::read_to_string(&file).expect("list"), both);

    missed(&root, &[ZERO, EAT]);
    let (code, out) = gk(&root, &["baseline", "rust/mutants"], &[]);
    assert_eq!(code, 1, "{out}");
    assert!(
        out.contains("new   src/lib.rs: replace < with <= in eat"),
        "{out}"
    );
    let shrunk = "src/lib.rs: replace add -> u32 with 0\n";
    assert_eq!(fs::read_to_string(&file).expect("list"), shrunk);

    missed(&root, &[]);
    let slow = [("FAKE_SLOW", "1")];
    let (code, out) = gk(&root, &["baseline", "rust/mutants"], &slow);
    assert_ne!(code, 0, "{out}");
    assert!(
        out.contains("rust/mutants: the run did not finish (cap reached after 0 mutants in 1 s"),
        "{out}"
    );
    assert_eq!(fs::read_to_string(&file).expect("list"), shrunk);
}
