use crate::support::{CONFIG, gk, repo};
use std::fs;

const BUILD_SHAPE: &str = "about = \"build shape\"\nfix = \"none\"\nbudget_secs = 5\n\n[[step]]\ncheck = \"build-shape\"\n";
const FAST: &str =
    "[profile.dev]\ndebug = \"line-tables-only\"\n\n[profile.dev.package.\"*\"]\ndebug = false\n";

#[test]
fn build_shape_baseline_writes_a_crate_ceiling_lowers_it_and_never_raises_it() {
    let root = repo("build-shape", CONFIG, &[("build-shape", BUILD_SHAPE)]);
    let manifest = format!("[package]\nname = \"a\"\n\n{FAST}");
    fs::write(root.join("Cargo.toml"), manifest).expect("manifest");
    fs::create_dir_all(root.join("tests")).expect("tests");
    let test = |name: &str| root.join("tests").join(format!("{name}.rs"));
    for name in ["x", "y", "z"] {
        fs::write(test(name), "").expect("test file");
    }
    let (code, out) = gk(&root, &["check"], &[]);
    assert_eq!(code, 1, "{out}");
    assert!(
        out.contains("build-shape-a: 3 integration-test binaries, over 1"),
        "{out}"
    );

    let today = [("GATEKEEPER_TODAY", "2026-12-09")];
    let ceiling =
        |file: &str| fs::read_to_string(root.join("ci/ratchet/build-shape-a.d").join(file));
    let (code, out) = gk(&root, &["baseline", "local/build-shape"], &today);
    assert_eq!(code, 0, "{out}");
    assert_eq!(
        ceiling("2026-12-09-3.toml").expect("first"),
        "ceiling = 3\n"
    );
    let (code, out) = gk(&root, &["check"], &[]);
    assert_eq!(code, 0, "{out}");

    fs::remove_file(test("z")).expect("fold one");
    let (code, out) = gk(&root, &["check"], &[]);
    assert_eq!(code, 1, "{out}");
    assert!(
        out.contains("build-shape-a: 2 integration-test binaries, a step under the ceiling 3: ./.gatekeeper/run baseline rust/build-shape"),
        "{out}"
    );
    let (code, out) = gk(&root, &["baseline", "local/build-shape"], &today);
    assert_eq!(code, 0, "{out}");
    assert_eq!(
        ceiling("2026-12-09-2.toml").expect("lowered"),
        "ceiling = 2\n"
    );
    let (code, out) = gk(&root, &["check"], &[]);
    assert_eq!(code, 0, "{out}");

    fs::write(test("z"), "").expect("one more");
    let (code, out) = gk(&root, &["baseline", "local/build-shape"], &today);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("nothing written"), "{out}");
    let (code, out) = gk(&root, &["check"], &[]);
    assert_eq!(code, 1, "{out}");
    assert!(
        out.contains("build-shape-a: 3 integration-test binaries, over the ceiling 2"),
        "{out}"
    );
}

fn debug_repo(name: &str, config: &str, profiles: &str) -> std::path::PathBuf {
    let root = repo(name, config, &[("build-shape", BUILD_SHAPE)]);
    let manifest = format!("[package]\nname = \"a\"\n\n{profiles}");
    fs::write(root.join("Cargo.toml"), manifest).expect("manifest");
    root
}

#[test]
fn build_shape_fails_dev_debug_unset_or_full_dependency_debug_on_and_test_debug_raised() {
    let why = "dev and test builds keep line tables only and no dependency debug info";
    let cases = [
        (
            "[profile.dev]\nopt-level = 1\n\n[profile.dev.package.\"*\"]\ndebug = false\n",
            format!(
                "Cargo.toml: [profile.dev] debug = unset: {why}; set debug = \"line-tables-only\""
            ),
        ),
        (
            "[profile.dev]\ndebug = 2\n\n[profile.dev.package.\"*\"]\ndebug = false\n",
            format!("Cargo.toml: [profile.dev] debug = 2: {why}; set debug = \"line-tables-only\""),
        ),
        (
            "[profile.dev]\ndebug = \"line-tables-only\"\n\n[profile.dev.package.\"*\"]\ndebug = \"limited\"\n",
            format!(
                "Cargo.toml: [profile.dev.package.\"*\"] debug = \"limited\": {why}; set debug = false"
            ),
        ),
        (
            "[profile.dev]\ndebug = \"line-tables-only\"\n",
            format!(
                "Cargo.toml: [profile.dev.package.\"*\"] debug = unset: {why}; set debug = false"
            ),
        ),
        (
            &format!("{FAST}\n[profile.test]\ndebug = true\n"),
            format!("Cargo.toml: [profile.test] debug = true: {why}; drop the key"),
        ),
    ];
    for (profiles, want) in cases {
        let root = debug_repo("build-shape-debug", CONFIG, profiles);
        let (code, out) = gk(&root, &["check"], &[]);
        assert_eq!(code, 1, "{out}");
        assert!(out.contains(&want), "{want}\n{out}");
    }
}

#[test]
fn build_shape_leaves_other_profile_keys_alone() {
    let profiles = "[profile.dev]\ndebug = 0\nopt-level = 1\n\n[profile.dev.package.\"*\"]\ndebug = \"none\"\nopt-level = 3\n\n[profile.dev.package.helper]\ndebug = true\n\n[profile.test]\ndebug = false\nincremental = false\n";
    let root = debug_repo("build-shape-extra", CONFIG, profiles);
    let (code, out) = gk(&root, &["check"], &[]);
    assert_eq!(code, 0, "{out}");
}

#[test]
fn full_dev_debug_skips_the_debug_checks_but_not_lto_and_needs_a_reason() {
    let profiles = "[profile.dev]\ndebug = true\n\n[profile.test]\ndebug = 2\n";
    let excused = format!("{CONFIG}\n[rust]\nfull_dev_debug = \"firmware: GDB over JTAG\"\n");
    let root = debug_repo("build-shape-full", &excused, profiles);
    let (code, out) = gk(&root, &["check"], &[]);
    assert_eq!(code, 0, "{out}");

    let lto = format!("{profiles}lto = true\n");
    let root = debug_repo("build-shape-full", &excused, &lto);
    let (code, out) = gk(&root, &["check"], &[]);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("[profile.test] lto = true"), "{out}");
    assert!(!out.contains("debug ="), "{out}");

    let empty = format!("{CONFIG}\n[rust]\nfull_dev_debug = \" \"\n");
    let root = debug_repo("build-shape-full", &empty, profiles);
    let (code, out) = gk(&root, &["check"], &[]);
    assert_eq!(code, 2, "{out}");
    assert!(out.contains("`full_dev_debug` needs a reason"), "{out}");
}

#[test]
fn build_shape_takes_dev_debug_false_and_names_both_lines_when_neither_table_is_set() {
    let off = "[profile.dev]\ndebug = false\n\n[profile.dev.package.\"*\"]\ndebug = false\n";
    let root = debug_repo("build-shape-off", CONFIG, off);
    let (code, out) = gk(&root, &["check"], &[]);
    assert_eq!(code, 0, "{out}");

    let root = debug_repo("build-shape-neither", CONFIG, "");
    let (code, out) = gk(&root, &["check"], &[]);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("[profile.dev] debug = unset"), "{out}");
    assert!(
        out.contains("[profile.dev.package.\"*\"] debug = unset"),
        "{out}"
    );
}

#[test]
fn build_shape_notes_the_one_harness_fix_for_a_crate_held_under_its_ceiling() {
    let root = debug_repo("build-shape-hint", CONFIG, FAST);
    fs::create_dir_all(root.join("tests")).expect("tests");
    for name in ["a", "b", "c", "d", "e"] {
        fs::write(root.join("tests").join(format!("{name}.rs")), "").expect("test file");
    }
    let today = [("GATEKEEPER_TODAY", "2026-12-09")];
    assert_eq!(gk(&root, &["baseline", "local/build-shape"], &today).0, 0);
    let (code, out) = gk(&root, &["check"], &[]);
    assert_eq!(code, 0, "{out}");
    assert!(
        out.contains("build-shape-a 5 / ceiling 5: set autotests = false in its [package]"),
        "{out}"
    );
}
