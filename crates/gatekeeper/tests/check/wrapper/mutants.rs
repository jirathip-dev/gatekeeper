use std::fs;
use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::process::Command;

const CARGO: &str = r#"#!/bin/sh
printf '%s\n' "$@" > args
while [ "$1" != --output ]; do shift; done
mkdir -p "$2/mutants.out"
[ ! -f missed ] || cp missed "$2/mutants.out/missed.txt"
[ "$(cat code)" != hang ] || exec sleep 60
exit "$(cat code)"
"#;
const SURVIVOR: &str = "src/a.rs:1:1: replace held -> bool with true\n";

fn part(name: &str, code: &str, missed: Option<&str>, cap: &str) -> (Option<i32>, String) {
    let t = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    if t.exists() {
        fs::remove_dir_all(&t).expect("clean");
    }
    for dir in ["bin", "repo/scripts"] {
        fs::create_dir_all(t.join(dir)).expect("dir");
    }
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scripts/mutants.sh");
    fs::copy(script, t.join("repo/scripts/mutants.sh")).expect("copy");
    let cargo = t.join("bin/cargo");
    fs::write(&cargo, CARGO).expect("cargo");
    fs::set_permissions(&cargo, fs::Permissions::from_mode(0o755)).expect("chmod");
    fs::write(t.join("repo/code"), code).expect("code");
    if let Some(missed) = missed {
        fs::write(t.join("repo/missed"), missed).expect("missed");
    }
    let path = std::env::var("PATH").unwrap_or_default();
    let out = Command::new("sh")
        .args(["scripts/mutants.sh", "3"])
        .current_dir(t.join("repo"))
        .env("PATH", format!("{}:{path}", t.join("bin").display()))
        .env("MUTANTS_CAP", cap)
        .output()
        .expect("sh");
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    let text = text + &String::from_utf8_lossy(&out.stderr);
    let said = text.strip_prefix("part 3 of 0-24: gatekeeper-engine, shard 0/13\n");
    (
        out.status.code(),
        said.unwrap_or_else(|| panic!("{text}")).to_owned(),
    )
}

#[test]
fn a_mutant_that_hangs_the_tests_hides_no_survivor() {
    let (code, out) = part("mutants-hang-missed", "3", Some(SURVIVOR), "60");
    let want = format!("survivors, beside the mutants that timed out:\n{SURVIVOR}");
    assert_eq!((code, out), (Some(1), want));

    let (code, out) = part("mutants-hang", "3", Some(""), "60");
    let want = "no survivor: the mutants above that timed out hang the tests\n";
    assert_eq!((code, out.as_str()), (Some(0), want));

    let (code, out) = part("mutants-hang-unlisted", "3", None, "60");
    let want = "cargo mutants left no target/mutants/mutants.out/missed.txt: survivors can't be ruled out\n";
    assert_eq!((code, out.as_str()), (Some(1), want));
}

#[test]
fn every_other_end_of_cargo_mutants_is_the_scripts_own() {
    for (name, code, missed) in [("caught", 0, ""), ("missed", 2, SURVIVOR), ("red", 4, "")] {
        let ended = part(
            &format!("mutants-{name}"),
            &code.to_string(),
            Some(missed),
            "60",
        );
        assert_eq!(ended, (Some(code), String::new()));
    }
}

#[test]
fn a_part_that_reaches_the_cap_is_red() {
    let (code, out) = part("mutants-cap", "hang", Some(""), "1");
    assert_eq!(code, Some(1), "{out}");
    let want = "cap reached in 1 s: cut the parts smaller in scripts/mutants.sh\n";
    assert!(out.starts_with(want), "{out}");
}

#[test]
fn no_part_mutates_a_kani_proof_which_no_test_compiles() {
    assert_eq!(
        part("mutants-proofs", "0", Some(""), "60"),
        (Some(0), String::new())
    );
    let at = Path::new(env!("CARGO_TARGET_TMPDIR")).join("mutants-proofs/repo/args");
    let args = fs::read_to_string(at).expect("args");
    assert!(args.contains("\n--exclude\n**/tests/proofs/**\n"), "{args}");
}

#[test]
fn every_kani_proof_of_the_mutated_crates_is_in_the_folder_no_part_mutates() {
    let out = Command::new("grep")
        .args(["-rhA1", "--include=*.rs", "^ *#\\[cfg(kani)\\]"])
        .args(["gatekeeper-model/src", "gatekeeper-engine/src"])
        .current_dir(Path::new(env!("CARGO_MANIFEST_DIR")).join(".."))
        .output()
        .expect("grep");
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    let kani = |l: &&str| !l.starts_with("--") && l.trim() != "#[cfg(kani)]";
    let after: Vec<&str> = text.lines().filter(kani).collect();
    assert!(!after.is_empty(), "no proof is found in the sources");
    for line in after {
        let held = line.starts_with("#[path = \"") && line.contains("/tests/proofs/");
        assert!(held, "a part would mutate this proof: {line}");
    }
}
