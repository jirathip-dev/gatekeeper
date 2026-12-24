use crate::support::{CONFIG, OK, git, gk, repo};
use std::fs;

const WEB: &str =
    "about = \"web\"\nfix = \"none\"\nbudget_secs = 5\nrun = \"true\"\npaths = [\"web/**\"]\n";
const SRC: &str =
    "about = \"src\"\nfix = \"none\"\nbudget_secs = 5\nrun = \"true\"\npaths = [\"src/*.rs\"]\n";

#[test]
fn a_gate_with_no_changed_file_in_its_paths_is_skipped_unless_all_or_no_base() {
    let root = repo("scope", CONFIG, &[("web", WEB), ("src", SRC), ("c-ok", OK)]);
    git(&root, &["init", "-q"]);
    git(&root, &["add", "-A"]);
    git(&root, &["commit", "-q", "-m", "base"]);
    let base = git(&root, &["rev-parse", "HEAD"]);
    fs::create_dir_all(root.join("src")).expect("src");
    fs::write(root.join("src/a.rs"), "").expect("a.rs");
    let (code, out) = gk(&root, &["check", "--base", &base], &[]);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("· 1 files changed ·"), "{out}");
    let skip = out
        .lines()
        .find(|l| l.starts_with("skip  local/web"))
        .expect("web skipped");
    assert!(
        skip.ends_with("no changed file matches its paths"),
        "{skip}"
    );
    assert!(out.contains("ok    local/src"), "{out}");
    assert!(out.contains("ok    local/c-ok"), "{out}");
    git(&root, &["update-ref", "refs/remotes/origin/staging", &base]);
    let (_, lane) = gk(&root, &["check"], &[]);
    assert!(lane.contains("skip  local/web"), "{lane}");
    for args in [&["check", "--all"][..], &["check", "--ci"]] {
        let (code, out) = gk(&root, args, &[]);
        assert_eq!(code, 0, "{out}");
        assert!(out.contains("ok    local/web"), "{args:?}\n{out}");
        assert!(out.contains("· every gate ·"), "{out}");
    }
    git(&root, &["update-ref", "-d", "refs/remotes/origin/staging"]);
    let (_, no_base) = gk(&root, &["check"], &[]);
    assert!(no_base.contains("base none · every gate"), "{no_base}");
    assert!(no_base.contains("ok    local/web"), "{no_base}");
}

#[test]
fn a_changed_file_with_a_non_ascii_name_runs_the_gate_that_reads_it() {
    let src = SRC.replace("src/*.rs", "src/**");
    let root = repo("scope-non-ascii", CONFIG, &[("web", WEB), ("src", &src)]);
    fs::create_dir_all(root.join("src")).expect("src");
    fs::write(root.join("src/caf\u{e9} \u{e0b}.rs"), "a").expect("file");
    git(&root, &["init", "-q"]);
    git(&root, &["add", "-A"]);
    git(&root, &["commit", "-q", "-m", "base"]);
    let base = git(&root, &["rev-parse", "HEAD"]);
    fs::write(root.join("src/caf\u{e9} \u{e0b}.rs"), "b").expect("edit");
    let (code, out) = gk(&root, &["check", "--base", &base], &[]);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("ok    local/src"), "{out}");
    assert!(out.contains("skip  local/web"), "{out}");
}

#[test]
fn a_line_added_to_a_frozen_file_is_found_whatever_its_name() {
    let config = CONFIG.replace("packs = []", "packs = [\"core\"]");
    let root = repo("frozen-names", &config, &[]);
    fs::create_dir_all(root.join(".drover")).expect(".drover");
    fs::write(root.join(".drover/arch.toml"), "frozen = [\"src/*.rs\"]\n").expect("arch");
    fs::create_dir_all(root.join("src")).expect("src");
    let names = [
        "a",
        "b c",
        "caf\u{e9}",
        "d\"e",
        "f\\g",
        "h\ti",
        "j\u{1}\u{e9}k",
        "l \"m\"",
    ];
    let write = |text: &str| {
        for name in names {
            fs::write(root.join(format!("src/{name}.rs")), text).expect("file");
        }
    };
    write("one\n");
    git(&root, &["init", "-q"]);
    git(&root, &["add", "-A"]);
    git(&root, &["commit", "-q", "-m", "base"]);
    let base = git(&root, &["rev-parse", "HEAD"]);
    write("one\ntwo\n");
    let args = ["check", "--gate", "core/arch", "--base", &base];
    let (code, out) = gk(&root, &args, &[]);
    assert_eq!(code, 1, "{out}");
    for name in names {
        let found = format!("src/{name}.rs:2: `two` added to a frozen list");
        assert!(out.contains(&found), "{found}\n{out}");
    }
}
