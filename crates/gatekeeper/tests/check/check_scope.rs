use crate::common::git;
use crate::support::{CONFIG, OK, gk, repo};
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
    let ci = [("GITHUB_ACTIONS", "true")];
    let all = ["check", "--all"];
    for (args, env) in [(&all[..], &[][..]), (&["check"][..], &ci[..])] {
        let (code, out) = gk(&root, args, env);
        assert_eq!(code, 0, "{out}");
        assert!(out.contains("ok    local/web"), "{args:?} {env:?}\n{out}");
        assert!(out.contains("· every gate ·"), "{out}");
    }
    git(&root, &["update-ref", "-d", "refs/remotes/origin/staging"]);
    let (_, no_base) = gk(&root, &["check"], &[]);
    assert!(no_base.contains("base none · every gate"), "{no_base}");
    assert!(no_base.contains("ok    local/web"), "{no_base}");
}
