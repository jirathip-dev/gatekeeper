use std::fs;
use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::process::Command;

const NEXTEST: &str = r#"#!/bin/sh
if [ -f Cargo.toml ]; then built=$(cargo run -q --offline) || exit 101; else built=$(cat src/fix); fi
case "$built" in
  fix*) exit 0 ;;
  broken) exit 101 ;;
  untested) exit 4 ;;
  "half a bug") ran="1 passed, 1 failed" ;;
  *) ran="0 passed, 2 failed" ;;
esac
case "$*" in
  *--no-fail-fast*) echo "     Summary [   0.012s] 2 tests run: $ran, 440 skipped" ;;
  *) echo "     Summary [   0.012s] 1/2 tests run: 0 passed, 1 failed, 440 skipped" ;;
esac
exit 100
"#;

fn checkout(name: &str, bugs: &[(&str, &str)]) -> PathBuf {
    let t = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    if t.exists() {
        fs::remove_dir_all(&t).expect("clean");
    }
    for dir in [
        "bin",
        "repo/scripts",
        "repo/crates/a/src",
        "repo/crates/a/tests",
        "repo/ci/bugs",
        "repo/src",
    ] {
        fs::create_dir_all(t.join(dir)).expect("dir");
    }
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scripts/bug-proofs.sh");
    fs::copy(script, t.join("repo/scripts/bug-proofs.sh")).expect("copy");
    let nextest = t.join("bin/cargo-nextest");
    fs::write(&nextest, NEXTEST).expect("nextest");
    fs::set_permissions(&nextest, fs::Permissions::from_mode(0o755)).expect("chmod");
    fs::write(t.join("repo/.gitignore"), "target/\n").expect("ignore");
    fs::write(t.join("repo/src/fix"), "fix\n").expect("fix");
    fs::write(
        t.join("repo/crates/a/src/t.rs"),
        "fn bug_7_a() {}\nfn bug_7_b() {}\n",
    )
    .expect("test");
    for (n, patch) in bugs {
        fs::write(t.join(format!("repo/ci/bugs/{n}.patch")), patch).expect("patch");
    }
    let git = Command::new("git")
        .args(["init", "-q"])
        .current_dir(t.join("repo"))
        .status();
    assert!(git.expect("git").success());
    t
}

fn unfix(from: &str, to: &str) -> String {
    format!("Run: -p a --lib\n\n--- a/src/fix\n+++ b/src/fix\n@@ -1 +1 @@\n-{from}\n+{to}\n")
}

fn proofs(t: &Path, args: &[&str]) -> (Option<i32>, String) {
    let path = std::env::var("PATH").unwrap_or_default();
    let out = Command::new("sh")
        .arg("scripts/bug-proofs.sh")
        .args(args)
        .current_dir(t.join("repo"))
        .env("PATH", format!("{}:{path}", t.join("bin").display()))
        .output()
        .expect("sh");
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    (
        out.status.code(),
        text + &String::from_utf8_lossy(&out.stderr),
    )
}

#[test]
fn every_linked_test_has_a_patch_that_applies_to_the_fix_and_every_patch_a_test() {
    let t = checkout("bugs-links", &[("7", &unfix("fix", "bug"))]);
    assert_eq!(proofs(&t, &["links"]), (Some(0), String::new()));
    let t = checkout(
        "bugs-links-stale",
        &[
            ("7", &unfix("an older fix", "bug")),
            ("8", &unfix("fix", "bug").replace("Run: -p", "run")),
            (
                "9",
                "Run: -p a --lib\n\n--- a/crates/a/tests/t.rs\n+++ b/crates/a/tests/t.rs\n@@ -0,0 +1 @@\n+x\n",
            ),
        ],
    );
    fs::write(t.join("repo/crates/a/src/u.rs"), "fn bug_6_b() {}\n").expect("test");
    let want = "bug_6_: no ci/bugs/6.patch takes the fix of #6 out\n\
        ci/bugs/8.patch: no test is named bug_8_\n\
        ci/bugs/9.patch: no test is named bug_9_\n\
        ci/bugs/7.patch: it does not apply: cut it again from the fix as it is now\n\
        ci/bugs/8.patch: no `Run: -p <crate> --lib` or `Run: -p <crate> --test <target>` line\n\
        ci/bugs/9.patch: it changes a test, not the fix\n";
    assert_eq!(proofs(&t, &["links"]), (Some(1), want.to_owned()));
}

#[test]
fn a_test_outside_the_target_its_patch_runs_is_no_link() {
    let lib = unfix("fix", "bug");
    let t = checkout("bugs-links-outside", &[("7", &lib)]);
    fs::write(t.join("repo/crates/a/tests/t.rs"), "fn bug_7_c() {}\n").expect("test");
    let want = "crates/a/tests/t.rs: its bug_7_ test is outside `-p a --lib`, the target ci/bugs/7.patch runs\n";
    assert_eq!(proofs(&t, &["links"]), (Some(1), want.to_owned()));

    let t = checkout(
        "bugs-links-harness",
        &[("7", &lib.replace("--lib", "--test t"))],
    );
    fs::remove_file(t.join("repo/crates/a/src/t.rs")).expect("moved");
    fs::create_dir_all(t.join("repo/crates/a/tests/t")).expect("dir");
    for file in ["t.rs", "t/deep.rs"] {
        let at = t.join("repo/crates/a/tests").join(file);
        fs::write(at, "fn bug_7_c() {}\n").expect("test");
    }
    assert_eq!(proofs(&t, &["links"]), (Some(0), String::new()));
    fs::write(t.join("repo/crates/a/tests/tt.rs"), "fn bug_7_d() {}\n").expect("test");
    let want = "crates/a/tests/tt.rs: its bug_7_ test is outside `-p a --test t`, the target ci/bugs/7.patch runs\n";
    assert_eq!(proofs(&t, &["links"]), (Some(1), want.to_owned()));
}

#[test]
fn a_link_is_proven_only_by_each_of_its_own_tests_failing_without_the_fix() {
    let t = checkout("bugs-prove", &[("7", &unfix("fix", "bug"))]);
    let proven = "#7: red without its fix\n".to_owned();
    assert_eq!(proofs(&t, &["prove"]), (Some(0), proven));
    assert_eq!(
        fs::read_to_string(t.join("repo/src/fix")).expect("fix"),
        "fix\n"
    );
    let red = |name: &str, to: &str| {
        let t = checkout(name, &[("7", &unfix("fix", to))]);
        let (code, out) = proofs(&t, &["prove", "7"]);
        assert_eq!(code, Some(1), "{out}");
        out
    };
    let out = red("bugs-green", "fixed anyway");
    assert!(
        out.contains("the test of #7 does not fail without its fix"),
        "{out}"
    );
    let out = red("bugs-half", "half a bug");
    assert!(
        out.contains("not each of the 2 bug_7_ tests fails without its fix (2 tests run: 1 passed"),
        "{out}"
    );
    let out = red("bugs-broken", "broken");
    assert!(out.contains("it does not build without the fix"), "{out}");
    let out = red("bugs-untested", "untested");
    assert!(
        out.contains("-p a --lib runs no test named bug_7_"),
        "{out}"
    );
}

#[test]
fn a_second_proof_does_not_test_the_build_the_first_one_left() {
    let t = checkout("bugs-twice", &[("7", &unfix("fix", "bug"))]);
    let manifest = "[package]\nname = \"a\"\nedition = \"2024\"\n\n[workspace]\n";
    fs::write(t.join("repo/Cargo.toml"), manifest).expect("manifest");
    let main = "fn main() {\n    print!(\"{}\", include_str!(\"fix\"));\n}\n";
    fs::write(t.join("repo/src/main.rs"), main).expect("main");
    for run in ["first", "second"] {
        let proven = "#7: red without its fix\n".to_owned();
        assert_eq!(proofs(&t, &["prove", "7"]), (Some(0), proven), "{run} run");
    }
}

#[test]
fn a_linked_test_that_never_ran_is_not_proven() {
    let t = checkout("bugs-ignored", &[("7", &unfix("fix", "bug"))]);
    fs::write(t.join("repo/crates/a/src/u.rs"), "fn bug_7_c() {}\n").expect("test");
    let (code, out) = proofs(&t, &["prove"]);
    assert_eq!(code, Some(1), "{out}");
    assert!(
        out.contains("not each of the 3 bug_7_ tests fails without its fix (2 tests run: 0 passed"),
        "{out}"
    );
}

#[test]
fn nothing_is_proven_when_the_tests_are_red_with_the_fix_in() {
    let t = checkout("bugs-red", &[("7", &unfix("a bug", "bug"))]);
    fs::write(t.join("repo/src/fix"), "a bug\n").expect("unfixed");
    let (code, out) = proofs(&t, &["prove"]);
    assert_eq!(code, Some(1), "{out}");
    assert!(
        out.contains("red with every fix in, so nothing is proven"),
        "{out}"
    );
}
