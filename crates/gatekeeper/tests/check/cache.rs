use crate::support::{Root, executable, folder, git, gk, write};
use std::fs;

const CONFIG: &str = "packs = []\nintegration = \"staging\"\npin = \"checkout\"\n\n[cache]\n";
const KEYED: &str = "about = \"passes\"\nfix = \"none\"\nbudget_secs = 5\nrun = \"test ! -e target/flag\"\nversions = [\"echo 1\"]\n";
const SURE: &str =
    "packs = []\nintegration = \"staging\"\npin = \"checkout\"\n\n[cache]\nrecheck = 1000000\n";
const BARE: &str = "about = \"bare\"\nfix = \"none\"\nbudget_secs = 5\nrun = \"true\"\n";

fn repo(name: &str, config: &str, gates: &[(&str, &str)]) -> Root {
    let root = folder(name);
    fs::create_dir_all(root.join(".gatekeeper/gates")).expect("gates dir");
    fs::write(root.join(".gatekeeper/config.toml"), config).expect("config");
    fs::write(
        root.join(".gitignore"),
        "target/\ncache/\nreports/\nevent.json\n",
    )
    .expect("ignore");
    for (gate, text) in gates {
        fs::write(root.join(format!(".gatekeeper/gates/{gate}.toml")), text).expect("gate");
    }
    git(&root, &["init", "-q"]);
    git(&root, &["add", "-A"]);
    git(&root, &["commit", "-q", "-m", "base"]);
    root
}

const PR: [&str; 6] = ["check", "--ci", "--pr", "41", "--results", "cache/results"];

#[test]
fn a_second_check_prints_cached_with_its_proof() {
    let root = repo("cache-second", SURE, &[("keyed", KEYED), ("bare", BARE)]);
    let head = git(&root, &["rev-parse", "HEAD"]);
    let (code, first) = gk(&root, &["check"], &[]);
    assert_eq!(code, 0, "{first}");
    assert!(
        first.contains("· cache reads [\"host\"] writes [\"host\"]"),
        "{first}"
    );
    assert!(first.contains("ok    local/keyed"), "{first}");
    let (code, second) = gk(&root, &["check"], &[]);
    assert_eq!(code, 0, "{second}");
    let row = second
        .lines()
        .find(|l| l.starts_with("cached local/keyed"))
        .unwrap_or_else(|| panic!("no cached row:\n{second}"));
    assert!(
        row.ends_with(&format!("   lane run at {}", &head[..7])),
        "{row}"
    );
    assert!(second.contains("ok    local/bare"), "{second}");
    assert!(
        second.contains("2 gates passed · 1 of 2 gates cached · ran "),
        "{second}"
    );
    let (_, off) = gk(&root, &["check", "--no-cache"], &[]);
    assert!(off.contains("· cache off: --no-cache"), "{off}");
    assert!(off.contains("ok    local/keyed"), "{off}");
}

#[test]
fn a_cached_pass_that_fails_now_is_loud() {
    let config = format!("{CONFIG}recheck = 1\n");
    let root = repo("cache-loud", &config, &[("keyed", KEYED)]);
    assert_eq!(gk(&root, &["check"], &[]).0, 0);
    fs::write(root.join("target/flag"), "an undeclared input").expect("flag");
    let (code, out) = gk(&root, &["check"], &[]);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("FAIL  local/keyed"), "{out}");
    assert!(
        out.contains("      cached pass does not hold: it passed in lane run at "),
        "{out}"
    );
    assert!(
        out.contains("Add it to `paths`, or set `cache = false`."),
        "{out}"
    );
    assert!(out.contains("1 rechecked, 1 differed"), "{out}");
    fs::remove_file(root.join("target/flag")).expect("unflag");
    let (code, out) = gk(&root, &["check"], &[]);
    assert_eq!(code, 0, "{out}");
    assert!(
        out.contains("ok    local/keyed"),
        "the record was deleted: {out}"
    );
}

#[test]
fn list_shows_a_key_or_why_not() {
    let root = repo("cache-list", CONFIG, &[("keyed", KEYED), ("bare", BARE)]);
    let (code, out) = gk(&root, &["list"], &[]);
    assert_eq!(code, 0, "{out}");
    let line = |id: &str| {
        out.lines()
            .find(|l| l.starts_with(id))
            .unwrap_or_default()
            .to_owned()
    };
    assert!(line("local/keyed").contains("  key "), "{out}");
    assert!(line("local/keyed").ends_with("… 4 files"), "{out}");
    assert!(
        line("local/bare").ends_with("  not cached: a `run` step with no setup or versions"),
        "{out}"
    );
    let plain = repo(
        "cache-list-off",
        CONFIG.replace("[cache]\n", "").as_str(),
        &[("bare", BARE)],
    );
    let (_, out) = gk(&plain, &["list"], &[]);
    assert!(!out.contains("cached"), "{out}");
}

#[test]
fn check_ci_reads_and_writes_the_tiers_its_flags_name() {
    let root = repo("cache-tiers", SURE, &[("keyed", KEYED)]);
    let head = git(&root, &["rev-parse", "HEAD"]);
    let (code, first) = gk(&root, &PR, &[]);
    assert_eq!(code, 0, "{first}");
    assert!(
        first.contains("cache reads [\"integration\", \"pr-41\"] writes [\"pr-41\"]"),
        "{first}"
    );
    assert!(root.join("cache/results/pr-41").is_dir(), "{first}");
    let (code, second) = gk(&root, &PR, &[]);
    assert_eq!(code, 0, "{second}");
    let row = second
        .lines()
        .find(|l| l.starts_with("cached local/keyed"))
        .unwrap_or_else(|| panic!("no cached row:\n{second}"));
    assert!(
        row.ends_with(&format!("   pr-41 run at {}", &head[..7])),
        "{row}"
    );
    assert!(
        second.contains("1 of 1 gates cached · ran 0.0s · saved "),
        "{second}"
    );
    let push = [
        "check",
        "--ci",
        "--push",
        "staging",
        "--results",
        "cache/results",
    ];
    let (code, out) = gk(&root, &push, &[]);
    assert_eq!(code, 0, "{out}");
    assert!(
        out.contains("cache reads [] writes [\"integration\"]"),
        "{out}"
    );
    assert!(root.join("cache/results/integration").is_dir(), "{out}");
    let (_, other) = gk(&root, &["check", "--ci", "--results", "cache/results"], &[]);
    assert!(other.contains("cache off: not a pull request"), "{other}");
    assert!(other.contains("ok    local/keyed"), "{other}");
}

#[test]
fn a_rebuilt_repo_tool_misses() {
    let config = "packs = []\nintegration = \"staging\"\npin = \"checkout\"\n\n[tools]\nactionlint = \"target/al\"\n\n[cache]\nrecheck = 1000000\n";
    let gate =
        "about = \"t\"\nfix = \"none\"\nbudget_secs = 5\n\n[[step]]\ntool = \"actionlint\"\n";
    let root = repo("cache-own-tool", config, &[("tooled", gate)]);
    fs::create_dir_all(root.join("target")).expect("target");
    let tool = root.join("target/al");
    fs::write(&tool, "#!/bin/sh\nexit 0\n").expect("tool");
    executable(&tool);
    let (code, first) = gk(&root, &["check"], &[]);
    assert_eq!(code, 0, "{first}");
    let (_, second) = gk(&root, &["check"], &[]);
    assert!(second.contains("cached local/tooled"), "{second}");
    fs::write(&tool, "#!/bin/sh\n# rebuilt\nexit 0\n").expect("rebuilt");
    let (code, third) = gk(&root, &["check"], &[]);
    assert_eq!(code, 0, "{third}");
    assert!(third.contains("ok    local/tooled"), "{third}");
}

const PROJECTS: &str = "about = \"per project\"\nfix = \"none\"\nbudget_secs = 5\nrun = \"test ! -e target/flag\"\nversions = [\"echo 1\"]\nprojects = [\"pkgs/*\"]\n";

fn three_projects(name: &str, cache: &str) -> Root {
    let config = format!("{CONFIG}{cache}\n[scope]\ngraphs = [\"pnpm\"]\n");
    let root = repo(name, &config, &[("each", PROJECTS)]);
    let files = [
        ("pnpm-workspace.yaml", "packages:\n  - 'pkgs/*'\n"),
        ("pkgs/a/package.json", "{\"name\": \"a\"}"),
        (
            "pkgs/b/package.json",
            "{\"name\": \"b\", \"dependencies\": {\"a\": \"*\"}}",
        ),
        ("pkgs/c/package.json", "{\"name\": \"c\"}"),
    ];
    for (path, text) in files {
        fs::create_dir_all(root.join(path).parent().expect("parent")).expect("dir");
        fs::write(root.join(path), text).expect("file");
    }
    git(&root, &["add", "-A"]);
    git(&root, &["commit", "-q", "-m", "projects"]);
    root
}

#[test]
fn a_change_in_one_project_reruns_it_and_its_dependents_only() {
    let root = three_projects("cache-projects", "recheck = 1000000\n");
    let (code, list) = gk(&root, &["list"], &[]);
    assert_eq!(code, 0, "{list}");
    for project in ["pkgs/a", "pkgs/b", "pkgs/c"] {
        let at = format!("\n    {project}  key ");
        assert!(list.contains(&at), "{list}");
    }
    assert_eq!(gk(&root, &["check"], &[]).0, 0);
    fs::write(root.join("pkgs/a/index.js"), "changed").expect("edit");
    let (code, out) = gk(&root, &["check"], &[]);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("ok    local/each"), "{out}");
    assert!(out.contains("      selected: pkgs/a pkgs/b\n"), "{out}");
    assert!(out.contains("      projects: 2 run, 1 cached\n"), "{out}");
    assert!(out.contains("1 of 3 gates cached"), "{out}");
    let json = fs::read_to_string(root.join("target/gatekeeper/report.json")).expect("report");
    let report: serde_json::Value = serde_json::from_str(&json).expect("json");
    let cache = &report["jobs"][0]["gates"][0]["cache"]["projects"];
    assert_eq!(cache["pkgs/a"], "ran", "{json}");
    assert_eq!(cache["pkgs/b"], "ran", "{json}");
    assert!(cache["pkgs/c"]["cached"]["proof"].is_object(), "{json}");
    let (_, again) = gk(&root, &["check"], &[]);
    assert!(again.contains("cached local/each"), "{again}");
    assert!(again.contains("3 of 3 gates cached"), "{again}");
}

#[test]
fn a_ci_project_recheck_that_differs_fails_and_counts_each_project() {
    let root = three_projects("cache-projects-ci", "recheck = 1\n");
    assert_eq!(gk(&root, &PR, &[]).0, 0);
    fs::create_dir_all(root.join("target")).expect("target");
    fs::write(root.join("target/flag"), "an undeclared input").expect("flag");
    let (code, out) = gk(&root, &PR, &[]);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("cached pass does not hold"), "{out}");
    assert!(out.contains("3 rechecked, 3 differed"), "{out}");
}

#[test]
fn cached_laws_keep_provenance_without_claiming_fresh_execution() {
    let law = format!("{KEYED}\n[law]\nholds = [\".gatekeeper/config.toml\"]\n");
    let root = repo("cache-law", SURE, &[("law", &law)]);
    let head = git(&root, &["rev-parse", "HEAD"]);
    for state in ["passed", "cached"] {
        let (code, out) = gk(&root, &["check"], &[]);
        assert_eq!(code, 0, "{out}");
        let bytes = fs::read(root.join("target/gatekeeper/report.json")).expect("report");
        let report: serde_json::Value = serde_json::from_slice(&bytes).expect("json");
        let gate = &report["jobs"][0]["gates"][0];
        assert_eq!(gate["proof"]["status"], state);
        if state == "cached" {
            assert_eq!(gate["outcome"]["cached"]["proof"]["commit"], head);
            assert_eq!(gate["proof"]["harnesses"], serde_json::json!([]));
        }
    }
}

#[test]
fn a_checkouts_key_follows_the_sources_it_was_built_from() {
    let narrow = format!("{KEYED}paths = [\"docs/**\"]\n");
    let root = repo("cache-checkout-source", CONFIG, &[("keyed", &narrow)]);
    let key = |built: &str| {
        let at = root.join(built).display().to_string();
        let (code, out) = gk(&root, &["list"], &[("GATEKEEPER_CHECKOUT", &at)]);
        assert_eq!(code, 0, "{out}");
        let (_, key) = out.split_once("key ").expect("a key");
        key.split('…').next().expect("short").to_owned()
    };
    write(&root, "crates/a/src/lib.rs", "one");
    let (first, program) = (key(""), key("crates"));
    assert_ne!(first, program);
    git(&root, &["add", "-A"]);
    git(&root, &["commit", "-q", "-m", "sources"]);
    assert_eq!(key(""), first);
    write(&root, "crates/a/src/lib.rs", "two");
    assert_ne!(key(""), first);
    assert_eq!((key("crates"), key("none")), (program.clone(), program));
}
