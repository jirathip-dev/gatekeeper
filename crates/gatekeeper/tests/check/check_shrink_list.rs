use crate::common::git;
use crate::support::{CONFIG, gk, repo};
use std::fs;
use std::path::PathBuf;

const SHRINK_GATE: &str = "about = \"shrink list\"\nfix = \"shrink it\"\nbudget_secs = 15\n\n[[step]]\ncheck = \"shrink-list\"\n";
const RATCHET_GATE: &str =
    "about = \"ratchet\"\nfix = \"fix it\"\nbudget_secs = 5\n\n[[step]]\ncheck = \"ratchet\"\n";
const CFG: &str = r#"
[[shrink.list]]
name = "css"
globs = ["web/**/*.css"]
exclude = ["web/gen/**"]
list = "ci/legacy-css.txt"

[[shrink.count]]
name = "app-kinds"
run = "cat ci/kinds.count"
"#;

fn seeded_repo(name: &str) -> PathBuf {
    let root = repo(
        name,
        &format!("{CONFIG}{CFG}"),
        &[("shrink-list", SHRINK_GATE)],
    );
    fs::create_dir_all(root.join("web/gen")).expect("web");
    fs::create_dir_all(root.join("ci")).expect("ci");
    fs::write(root.join("web/a.css"), ".a {}\n").expect("a");
    fs::write(root.join("web/b.css"), ".b {}\n").expect("b");
    fs::write(root.join("web/gen/ignored.css"), ".g {}\n").expect("gen");
    fs::write(root.join("ci/kinds.count"), "2\n").expect("count");
    git(&root, &["init", "-q"]);
    git(&root, &["add", "-A"]);
    root
}

#[test]
fn shrink_list_passes_unconfigured_and_baselines_once_then_refuses_growth() {
    let empty = repo("shrink-empty", CONFIG, &[("shrink-list", SHRINK_GATE)]);
    let (code, out) = gk(&empty, &["check"], &[]);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("no [shrink]: nothing is listed"), "{out}");

    let root = seeded_repo("shrink-baseline");
    let (code, out) = gk(&root, &["check"], &[]);
    assert_eq!(code, 1, "{out}");
    assert!(
        out.contains("css: missing list file ci/legacy-css.txt"),
        "{out}"
    );
    assert!(out.contains("shrink-app-kinds: no ceiling"), "{out}");

    let today = [("GATEKEEPER_TODAY", "2026-12-20")];
    let (code, out) = gk(&root, &["baseline", "local/shrink-list"], &today);
    assert_eq!(code, 0, "{out}");
    assert_eq!(
        fs::read_to_string(root.join("ci/legacy-css.txt")).expect("list"),
        "web/a.css\nweb/b.css\n"
    );
    assert_eq!(
        fs::read_to_string(root.join("ci/ratchet/shrink-app-kinds.d/2026-12-20-2.toml"))
            .expect("ceiling"),
        "ceiling = 2\n"
    );
    let (code, out) = gk(&root, &["check"], &[]);
    assert_eq!(code, 0, "{out}");
    assert!(
        out.contains("css 2 files, shrink-app-kinds 2 items / ceiling 2"),
        "{out}"
    );
    let (code, out) = gk(&root, &["baseline", "local/shrink-list"], &today);
    assert_eq!(code, 0, "{out}");
    assert_eq!(out.matches("nothing written").count(), 2, "{out}");

    fs::write(root.join("web/c.css"), ".c {}\n").expect("c");
    let (code, out) = gk(&root, &["check"], &[]);
    assert_eq!(code, 1, "{out}");
    assert!(
        out.contains("css: web/c.css is not on ci/legacy-css.txt"),
        "{out}"
    );
    let (code, out) = gk(&root, &["baseline", "local/shrink-list"], &today);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("new   css: web/c.css"), "{out}");
}

#[test]
fn shrink_list_fails_stale_entries_and_shrinks_down_to_zero() {
    let root = seeded_repo("shrink-zero");
    let today = [("GATEKEEPER_TODAY", "2026-12-20")];
    assert_eq!(gk(&root, &["baseline", "local/shrink-list"], &today).0, 0);

    fs::remove_file(root.join("web/a.css")).expect("rm a");
    fs::write(root.join("ci/kinds.count"), "1\n").expect("count 1");
    let (code, out) = gk(&root, &["check"], &[]);
    assert_eq!(code, 1, "{out}");
    assert!(
        out.contains("css: stale entry in ci/legacy-css.txt: web/a.css"),
        "{out}"
    );
    assert!(
        out.contains("shrink-app-kinds: 1 items, a step under the ceiling 2"),
        "{out}"
    );

    assert_eq!(gk(&root, &["baseline", "local/shrink-list"], &today).0, 0);
    assert_eq!(
        fs::read_to_string(root.join("ci/legacy-css.txt")).expect("shrunk"),
        "web/b.css\n"
    );
    assert_eq!(gk(&root, &["check"], &[]).0, 0);

    fs::remove_file(root.join("web/b.css")).expect("rm b");
    fs::write(root.join("ci/kinds.count"), "0\n").expect("count 0");
    assert_eq!(gk(&root, &["baseline", "local/shrink-list"], &today).0, 0);
    assert_eq!(
        fs::read_to_string(root.join("ci/legacy-css.txt")).expect("empty"),
        ""
    );
    assert_eq!(
        fs::read_to_string(root.join("ci/ratchet/shrink-app-kinds.d/2026-12-20-0.toml"))
            .expect("zero"),
        "ceiling = 0\n"
    );
    let (code, out) = gk(&root, &["check"], &[]);
    assert_eq!(code, 0, "{out}");
    assert!(
        out.contains("css 0 files, shrink-app-kinds 0 items / ceiling 0"),
        "{out}"
    );
}

#[test]
fn ratchet_refuses_added_shrink_list_entries_without_a_trailer() {
    let list_cfg = format!(
        "{CONFIG}\n[[shrink.list]]\nname = \"css\"\nglobs = [\"web/**/*.css\"]\nlist = \"ci/legacy-css.txt\"\n"
    );
    let root = repo("shrink-ratchet", &list_cfg, &[("ratchet", RATCHET_GATE)]);
    fs::create_dir_all(root.join("ci")).expect("ci");
    fs::create_dir_all(root.join("web")).expect("web");
    fs::write(root.join("web/a.css"), ".a {}\n").expect("a");
    fs::write(root.join("ci/legacy-css.txt"), "web/a.css\n").expect("list");
    git(&root, &["init", "-q"]);
    git(&root, &["add", "-A"]);
    git(&root, &["commit", "-q", "-m", "base"]);
    let base = git(&root, &["rev-parse", "HEAD"]);

    fs::write(root.join("web/b.css"), ".b {}\n").expect("b");
    fs::write(root.join("ci/legacy-css.txt"), "web/a.css\nweb/b.css\n").expect("grown");
    git(&root, &["add", "-A"]);
    git(&root, &["commit", "-q", "-m", "sneak legacy css"]);

    let (code, out) = gk(&root, &["check", "--base", base.trim()], &[]);
    assert_eq!(code, 1, "{out}");
    assert!(
        out.contains("ci/legacy-css.txt: 1 line added; a list only shrinks (a raise carries `Ratchet: shrink-css"),
        "{out}"
    );

    git(
        &root,
        &[
            "commit",
            "-q",
            "--amend",
            "-m",
            "allow legacy css\n\nRatchet: shrink-css 1 → 2 (#392, q1)",
        ],
    );
    let (code, out) = gk(&root, &["check", "--base", base.trim()], &[]);
    assert_eq!(code, 0, "{out}");
}

#[test]
fn shrink_config_rejects_bad_entries() {
    let cases = [
        (
            "shrink-dup-name",
            "[[shrink.list]]\nname = \"css\"\nglobs = [\"*.css\"]\nlist = \"a.txt\"\n[[shrink.count]]\nname = \"css\"\nrun = \"echo 0\"\n",
            "is named twice",
        ),
        (
            "shrink-empty-globs",
            "[[shrink.list]]\nname = \"css\"\nglobs = []\nlist = \"a.txt\"\n",
            "names no glob",
        ),
        (
            "shrink-bad-list",
            "[[shrink.list]]\nname = \"css\"\nglobs = [\"*.css\"]\nlist = \"../a.txt\"\n",
            "is not a repo-relative path",
        ),
        (
            "shrink-dup-list",
            "[[shrink.list]]\nname = \"a\"\nglobs = [\"*.css\"]\nlist = \"same.txt\"\n[[shrink.list]]\nname = \"b\"\nglobs = [\"*.scss\"]\nlist = \"same.txt\"\n",
            "is already used by another list",
        ),
        (
            "shrink-empty-run",
            "[[shrink.count]]\nname = \"kinds\"\nrun = \"   \"\n",
            "names no command",
        ),
        (
            "shrink-self-match",
            "[[shrink.list]]\nname = \"docs\"\nglobs = [\"ci/**/*.txt\"]\nlist = \"ci/legacy.txt\"\n",
            "matches its own globs",
        ),
    ];
    for (dir, extra, want) in cases {
        let root = repo(dir, &format!("{CONFIG}\n{extra}"), &[]);
        let (code, out) = gk(&root, &["check"], &[]);
        assert_eq!(code, 2, "{dir}: {out}");
        assert!(out.contains(want), "{dir}: {out}");
    }
}

fn ratchet_base(name: &str) -> (PathBuf, String) {
    let cfg = format!("{CONFIG}{CFG}");
    let root = repo(name, &cfg, &[("ratchet", RATCHET_GATE)]);
    fs::create_dir_all(root.join("ci")).expect("ci");
    fs::create_dir_all(root.join("web")).expect("web");
    fs::write(root.join("web/a.css"), ".a {}\n").expect("a");
    fs::write(root.join("ci/legacy-css.txt"), "web/a.css\n").expect("list");
    fs::write(root.join("ci/kinds.count"), "2\n").expect("count");
    git(&root, &["init", "-q"]);
    git(&root, &["add", "-A"]);
    git(&root, &["commit", "-q", "-m", "base"]);
    let base = git(&root, &["rev-parse", "HEAD"]).trim().to_owned();
    (root, base)
}

#[test]
fn ratchet_blocks_moved_dropped_or_loosened_shrink_entries() {
    let (root, base) = ratchet_base("shrink-ratchet-bypass");
    let moved_cfg = format!(
        "{CONFIG}\n[[shrink.list]]\nname = \"css\"\nglobs = [\"web/**/*.css\"]\nexclude = [\"web/gen/**\"]\nlist = \"ci/legacy-v2.txt\"\n\n[[shrink.count]]\nname = \"app-kinds\"\nrun = \"cat ci/kinds.count\"\n"
    );
    fs::write(root.join(".gatekeeper/config.toml"), &moved_cfg).expect("cfg");
    fs::write(root.join("ci/legacy-v2.txt"), "web/a.css\n").expect("same");
    let (code, out) = gk(&root, &["check", "--base", &base], &[]);
    assert_eq!(code, 0, "{out}");

    fs::write(root.join("ci/legacy-v2.txt"), "web/a.css\nweb/b.css\n").expect("moved grow");
    let (code, out) = gk(&root, &["check", "--base", &base], &[]);
    assert_eq!(code, 1, "{out}");
    assert!(
        out.contains("ci/legacy-v2.txt: 1 line added; a list only shrinks"),
        "{out}"
    );

    let widened_cfg = format!(
        "{CONFIG}\n[[shrink.list]]\nname = \"css\"\nglobs = [\"web/a.css\"]\nexclude = [\"web/gen/**\", \"web/b.css\"]\nlist = \"ci/legacy-css.txt\"\n\n[[shrink.count]]\nname = \"app-kinds\"\nrun = \"echo 0\"\n"
    );
    fs::write(root.join(".gatekeeper/config.toml"), &widened_cfg).expect("widened");
    let (code, out) = gk(&root, &["check", "--base", &base], &[]);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("`css` narrowed globs"), "{out}");
    assert!(out.contains("`css` widened exclude"), "{out}");
    assert!(out.contains("`app-kinds` changed its command"), "{out}");

    fs::write(root.join(".gatekeeper/config.toml"), CONFIG).expect("dropped");
    let (code, out) = gk(&root, &["check", "--base", &base], &[]);
    assert_eq!(code, 1, "{out}");
    assert!(
        out.contains("[[shrink.list]] `css` was removed or renamed"),
        "{out}"
    );
    assert!(
        out.contains("[[shrink.count]] `app-kinds` was removed or renamed"),
        "{out}"
    );

    git(&root, &["add", "-A"]);
    git(
        &root,
        &[
            "commit",
            "-q",
            "-m",
            "retire shrink rules\n\nRatchet: shrink-css 1 → 0 (#392, q1)\nRatchet: shrink-app-kinds 2 → 0 (#392, q2)",
        ],
    );
    let (code, out) = gk(&root, &["check", "--base", &base], &[]);
    assert_eq!(code, 0, "{out}");
}

#[test]
fn baseline_writes_nothing_when_a_count_command_fails() {
    let failing_cfg = format!(
        "{CONFIG}\n[[shrink.list]]\nname = \"css\"\nglobs = [\"web/**/*.css\"]\nlist = \"ci/legacy-css.txt\"\n\n[[shrink.count]]\nname = \"broken\"\nrun = \"exit 7\"\n"
    );
    let root = repo(
        "shrink-baseline-atomic",
        &failing_cfg,
        &[("shrink-list", SHRINK_GATE)],
    );
    fs::create_dir_all(root.join("ci")).expect("ci");
    fs::create_dir_all(root.join("web")).expect("web");
    fs::write(root.join("web/a.css"), ".a {}\n").expect("a");
    fs::write(root.join("ci/legacy-css.txt"), "web/a.css\nweb/gone.css\n").expect("list");
    let today = [("GATEKEEPER_TODAY", "2026-12-20")];
    let (code, out) = gk(&root, &["baseline", "local/shrink-list"], &today);
    assert_eq!(code, 2, "{out}");
    assert!(out.contains("shrink-broken"), "{out}");
    assert_eq!(
        fs::read_to_string(root.join("ci/legacy-css.txt")).expect("untouched"),
        "web/a.css\nweb/gone.css\n"
    );
}

#[test]
fn shrink_list_handles_non_git_repos_and_rejects_non_canonical_entries() {
    let cfg = format!(
        "{CONFIG}\n[[shrink.list]]\nname = \"css\"\nglobs = [\"**/*.css\"]\nlist = \"ci/legacy-css.txt\"\n"
    );
    let root = repo("shrink-no-git", &cfg, &[("shrink-list", SHRINK_GATE)]);
    fs::create_dir_all(root.join("ci")).expect("ci");
    fs::create_dir_all(root.join("web")).expect("web");
    fs::create_dir_all(root.join("target")).expect("target");
    fs::write(root.join("web/targets.css"), ".t {}\n").expect("targets");
    fs::write(root.join("target/generated.css"), ".g {}\n").expect("gen");
    fs::write(root.join("ci/legacy-css.txt"), "web/targets.css\n").expect("list");

    let (code, out) = gk(&root, &["check"], &[]);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("css 1 files"), "{out}");

    fs::write(root.join("ci/legacy-css.txt"), "./web/targets.css\n").expect("bad path");
    let (code, out) = gk(&root, &["check"], &[]);
    assert_eq!(code, 1, "{out}");
    assert!(
        out.contains("css: invalid path in ci/legacy-css.txt: ./web/targets.css"),
        "{out}"
    );
    let (code, out) = gk(&root, &["baseline", "local/shrink-list"], &[]);
    assert_eq!(code, 2, "{out}");
    assert!(out.contains("invalid path in ci/legacy-css.txt"), "{out}");
    assert_eq!(
        fs::read_to_string(root.join("ci/legacy-css.txt")).expect("kept"),
        "./web/targets.css\n"
    );
}
