mod common;

use common::git;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const CONFIG: &str = "packs = []\nintegration = \"staging\"\npin = \"checkout\"\n";

fn repo(name: &str, config: &str, gates: &[(&str, &str)]) -> PathBuf {
    let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    if root.exists() {
        fs::remove_dir_all(&root).expect("clean");
    }
    fs::create_dir_all(root.join(".gatekeeper/gates")).expect("gates dir");
    fs::write(root.join(".gatekeeper/config.toml"), config).expect("config");
    for (gate, text) in gates {
        fs::write(root.join(format!(".gatekeeper/gates/{gate}.toml")), text).expect("gate");
    }
    root
}

fn gk(root: &Path, args: &[&str], env: &[(&str, &str)]) -> (i32, String) {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_gatekeeper"));
    cmd.args(args)
        .current_dir(root)
        .env("XDG_CACHE_HOME", root.join("cache"));
    for var in [
        "GITHUB_ACTIONS",
        "RUNNER_ENVIRONMENT",
        "GATEKEEPER_CACHE_HIT",
        "GATEKEEPER_JOB_START",
    ] {
        cmd.env_remove(var);
    }
    cmd.envs(env.iter().copied());
    let Output {
        status,
        stdout,
        stderr,
        ..
    } = cmd.output().expect("gatekeeper runs");
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&stdout),
        String::from_utf8_lossy(&stderr)
    );
    (status.code().expect("exit code"), text)
}

const UNIT: &str = "about = \"unit tests per project\"\nfix = \"none\"\nbudget_secs = 5\nprojects = [\"crates/*\"]\nrun = \"echo ran {projects}\"\n";

fn workspace(root: &Path) {
    let crates = [
        ("a", ""),
        ("b", "\n[dependencies]\na = { path = \"../a\" }\n"),
        ("c", ""),
    ];
    fs::write(
        root.join("Cargo.toml"),
        "[workspace]\nmembers = [\"crates/*\"]\n",
    )
    .expect("ws");
    fs::write(root.join(".gitignore"), "target/\n").expect("ignore");
    for (name, deps) in crates {
        fs::create_dir_all(root.join("crates").join(name)).expect("crate dir");
        let manifest = format!("[package]\nname = \"{name}\"\n{deps}");
        fs::write(root.join(format!("crates/{name}/Cargo.toml")), manifest).expect("crate");
    }
}

#[test]
fn a_projects_gate_runs_over_the_affected_projects_and_a_file_outside_them_widens_the_run() {
    let config = format!("{CONFIG}\n[scope]\ngraphs = [\"cargo\"]\nignore = [\"docs/**\"]\n");
    let root = repo("affected", &config, &[("unit", UNIT)]);
    workspace(&root);
    git(&root, &["init", "-q"]);
    git(&root, &["add", "-A"]);
    git(&root, &["commit", "-q", "-m", "base"]);
    let base = git(&root, &["rev-parse", "HEAD"]);
    fs::write(root.join("crates/a/lib.rs"), "").expect("change");
    let (code, out) = gk(&root, &["check", "--base", &base], &[]);
    assert_eq!(code, 0, "{out}");
    assert!(
        out.contains("scope: 2 affected projects: crates/a crates/b"),
        "{out}"
    );
    assert!(out.contains("      selected: crates/a crates/b"), "{out}");
    let log = fs::read_to_string(root.join("target/gatekeeper/local-unit.log")).expect("log");
    assert!(log.contains("ran crates/a crates/b\n"), "{log}");
    git(&root, &["add", "-A"]);
    git(&root, &["commit", "-q", "-m", "a"]);
    let base = git(&root, &["rev-parse", "HEAD"]);
    fs::create_dir_all(root.join("docs")).expect("docs");
    fs::write(root.join("docs/guide.md"), "").expect("doc");
    let (code, out) = gk(&root, &["check", "--base", &base], &[]);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("scope: 0 affected projects"), "{out}");
    assert!(
        out.contains("every changed file matches [scope] ignore"),
        "{out}"
    );
    fs::write(root.join("README.md"), "").expect("readme");
    let (code, out) = gk(&root, &["check", "--base", &base], &[]);
    assert_eq!(code, 0, "{out}");
    let widened = "scope: every project: `README.md` is outside every project";
    assert!(out.contains(widened), "{out}");
    assert!(
        out.contains("      selected: crates/a crates/b crates/c"),
        "{out}"
    );
    let reports = root.join("reports/gates-local");
    fs::create_dir_all(&reports).expect("reports");
    fs::copy(
        root.join("target/gatekeeper/report.json"),
        reports.join("report.json"),
    )
    .expect("copy");
    let (code, done) = gk(&root, &["ci", "done", "--reports", "reports"], &[]);
    assert_eq!(code, 0, "{done}");
    assert!(done.contains(widened), "{done}");
    assert!(
        done.contains("- selected by local/unit in local: crates/a crates/b crates/c"),
        "{done}"
    );
}

const SHARDED: &str = "about = \"sharded\"\nfix = \"none\"\nbudget_secs = 5\nshards = { hosted = 3, self-hosted = 2 }\nrun = \"echo {shard}\"\n";
const DB_LEG: &str =
    "about = \"db\"\nfix = \"none\"\nbudget_secs = 5\nleg = \"db\"\nrun = \"true\"\n";
const SEED_LEG: &str =
    "about = \"seed\"\nfix = \"none\"\nbudget_secs = 5\nleg = \"seed\"\nrun = \"true\"\n";
const LEGS: &str =
    "\n[legs.db]\nplatform = \"linux\"\n\n[legs.seed]\nplatform = \"linux\"\nafter = \"db\"\n";

#[test]
fn ci_plan_splits_a_sharded_gate_per_runner_kind_and_puts_after_legs_in_their_own_matrix() {
    let root = repo(
        "ci-shards",
        &format!("{CONFIG}{LEGS}"),
        &[("unit", SHARDED), ("db", DB_LEG), ("seed", SEED_LEG)],
    );
    let (code, out) = gk(&root, &["ci", "plan"], &[]);
    assert_eq!(code, 0, "{out}");
    let (matrix, after) = out.trim().split_once('\n').expect("two lines");
    let matrix: serde_json::Value =
        serde_json::from_str(matrix.strip_prefix("matrix=").expect("matrix")).expect("json");
    let jobs: Vec<String> = matrix["include"]
        .as_array()
        .expect("include")
        .iter()
        .map(|j| format!("{} {} {}", j["leg"], j["shard"], j["artifact"]))
        .collect();
    assert_eq!(
        jobs,
        [
            r#""db" "" "gates-db""#,
            r#""local" "1/3" "gates-local-1""#,
            r#""local" "2/3" "gates-local-2""#,
            r#""local" "3/3" "gates-local-3""#,
        ]
    );
    assert!(
        after.contains(r#""after":"db""#) && after.contains(r#""leg":"seed""#),
        "{after}"
    );
    let self_hosted = r#"{"linux": ["self-hosted", "linux"]}"#;
    let (_, out) = gk(&root, &["ci", "plan", "--runners", self_hosted], &[]);
    assert!(
        out.contains(r#""shard":"2/2""#) && !out.contains("3/3"),
        "{out}"
    );
    let (code, out) = gk(&root, &["ci", "done", "--reports", "reports"], &[]);
    assert_eq!(code, 1);
    assert!(out.contains("job local 3/3: no report"), "{out}");
    let ci = [("GITHUB_ACTIONS", "true")];
    let (code, out) = gk(&root, &["check", "--leg", "local", "--shard", "2/3"], &ci);
    assert_eq!(code, 0, "{out}");
    let log = fs::read_to_string(root.join("target/gatekeeper/local-unit.log")).expect("log");
    assert!(log.contains("2/3\n"), "{log}");
    let (code, out) = gk(&root, &["check", "--leg", "local", "--shard", "2/4"], &ci);
    assert_eq!(code, 2);
    assert!(
        out.contains("--shard 2/4: leg local splits into 3 here"),
        "{out}"
    );
}

#[test]
fn a_leg_the_config_does_not_back_is_a_config_error() {
    let nowhere = repo("leg-missing", CONFIG, &[("db", DB_LEG)]);
    let (code, out) = gk(&nowhere, &["check"], &[]);
    assert_eq!(code, 2);
    assert!(
        out.contains("local/db: leg `db` has no [legs.db] in the config"),
        "{out}"
    );
    let chained = format!("{CONFIG}{LEGS}\n[legs.late]\nplatform = \"linux\"\nafter = \"seed\"\n");
    let late =
        "about = \"late\"\nfix = \"none\"\nbudget_secs = 5\nleg = \"late\"\nrun = \"true\"\n";
    let root = repo(
        "legs-chained",
        &chained,
        &[("db", DB_LEG), ("seed", SEED_LEG), ("late", late)],
    );
    let (code, out) = gk(&root, &["check"], &[]);
    assert_eq!(code, 2);
    assert!(out.contains("[legs.late] after = `seed`"), "{out}");
}

#[test]
fn ci_done_prints_each_legs_time_against_the_entry_and_writes_this_runs() {
    let one = "about = \"one\"\nfix = \"none\"\nbudget_secs = 5\nrun = \"true\"\n";
    let root = repo("legs", CONFIG, &[("one", one)]);
    let (code, out) = gk(&root, &["check"], &[]);
    assert_eq!(code, 0, "{out}");
    let text = fs::read_to_string(root.join("target/gatekeeper/report.json")).expect("report");
    let mut report: serde_json::Value = serde_json::from_str(&text).expect("json");
    report["jobs"][0]["setup"] = 10_000.into();
    report["jobs"][0]["gates"][0]["took"] = 90_000.into();
    let reports = root.join("reports/gates-local");
    fs::create_dir_all(&reports).expect("reports");
    fs::write(reports.join("report.json"), report.to_string()).expect("write");
    let args = ["ci", "done", "--reports", "reports", "--timings-out", "out"];
    let (code, done) = gk(&root, &args, &[]);
    assert_eq!(code, 0, "{done}");
    assert!(done.contains("\nlegs: local 1m40s\n"), "{done}");
    let entry = root.join("entry");
    fs::create_dir_all(&entry).expect("entry");
    fs::write(
        entry.join("health.json"),
        r#"{"schema": 1, "legs": {"local": 60000}}"#,
    )
    .expect("health");
    let mut args = args.to_vec();
    args.extend(["--entry", "entry"]);
    let (code, done) = gk(&root, &args, &[]);
    assert_eq!(code, 0, "a slower leg only warns: {done}");
    assert!(
        done.contains("legs: local 1m40s (integration 1m00s) WARN +66%"),
        "{done}"
    );
    fs::write(
        entry.join("health.json"),
        r#"{"schema": 1, "legs": {"local": 95000}}"#,
    )
    .expect("health");
    let (_, done) = gk(&root, &args, &[]);
    assert!(
        done.contains("legs: local 1m40s (integration 1m35s)\n"),
        "{done}"
    );
    let written: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(root.join("out/health.json")).expect("written"))
            .expect("json");
    assert_eq!(written["legs"]["local"], 100_000, "{written}");
}

fn legs_of(out: &str) -> Vec<String> {
    out.lines()
        .filter_map(|l| {
            l.split_once('=')
                .filter(|(k, _)| ["matrix", "after"].contains(k))
        })
        .flat_map(|(_, json)| {
            let m: serde_json::Value = serde_json::from_str(json).expect("json");
            m["include"].as_array().expect("include").clone()
        })
        .map(|j| j["leg"].as_str().expect("leg").to_owned())
        .collect()
}

#[test]
fn ci_plan_light_drops_the_legs_on_a_pull_request_only() {
    let one = "about = \"one\"\nfix = \"none\"\nbudget_secs = 5\nrun = \"true\"\n";
    let root = repo(
        "ci-light",
        &format!("{CONFIG}{LEGS}"),
        &[("one", one), ("db", DB_LEG), ("seed", SEED_LEG)],
    );
    let event = root.join("event.json");
    fs::write(
        &event,
        r#"{"pull_request": {"head": {"repo": {"full_name": "o/r"}}}}"#,
    )
    .expect("event");
    let event = event.to_string_lossy();
    let pr = [
        ("GITHUB_ACTIONS", "true"),
        ("GITHUB_EVENT_NAME", "pull_request"),
        ("GITHUB_REF", "refs/pull/41/merge"),
        ("GITHUB_REPOSITORY", "o/r"),
        ("GITHUB_EVENT_PATH", &event),
    ];
    let push = [
        ("GITHUB_ACTIONS", "true"),
        ("GITHUB_EVENT_NAME", "push"),
        ("GITHUB_REF_NAME", "staging"),
    ];
    let all = ["db", "local", "seed"];
    let (code, out) = gk(&root, &["ci", "plan", "--light"], &pr);
    assert_eq!(code, 0, "{out}");
    assert_eq!(legs_of(&out), ["local"]);
    assert_eq!(legs_of(&gk(&root, &["ci", "plan"], &pr).1), all);
    assert_eq!(
        legs_of(&gk(&root, &["ci", "plan", "--light"], &push).1),
        all
    );
    assert_eq!(legs_of(&gk(&root, &["ci", "plan", "--light"], &[]).1), all);
    let (code, out) = gk(&root, &["check", "--leg", "local"], &[]);
    assert_eq!(code, 0, "{out}");
    let reports = root.join("reports/gates-local");
    fs::create_dir_all(&reports).expect("reports");
    fs::copy(
        root.join("target/gatekeeper/report.json"),
        reports.join("report.json"),
    )
    .expect("copy");
    let done = ["ci", "done", "--reports", "reports", "--light"];
    let (code, out) = gk(&root, &done, &pr);
    assert_eq!(code, 0, "{out}");
    let (code, out) = gk(&root, &done, &push);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("job db: no report"), "{out}");
}

const CRATES: &str = "about = \"unit tests of the affected crates\"\nfix = \"none\"\nbudget_secs = 5\nprojects = [\"crates/*\"]\nrun = \"echo ran {projects} with {cargo-packages}\"\n";
const RUST: &str = "packs = [\"core\", \"rust\"]\nintegration = \"staging\"\npin = \"checkout\"\n\n[tools]\ncargo-machete = \"bin/fake\"\nactionlint = \"bin/fake\"\n";
const SCOPE: &str = "\n[scope]\ngraphs = [\"cargo\"]\nignore = [\"**/*.md\", \"docs/**\", \".github/workflows/**\"]\n";
const NAMES: [(&str, &str); 1] = [("DROVER_PRIVATE_NAMES", "no-such-name-here")];

fn rust_workspace(name: &str, config: &str) -> (PathBuf, String) {
    let root = repo(name, config, &[("unit", CRATES)]);
    workspace(&root);
    fs::write(root.join(".gitignore"), "target/\ncache/\nreports/\n").expect("ignore");
    fs::create_dir_all(root.join("bin")).expect("bin");
    let fake = root.join("bin/fake");
    fs::write(&fake, "#!/bin/sh\nexit 0\n").expect("fake tool");
    fs::set_permissions(&fake, fs::Permissions::from_mode(0o755)).expect("chmod");
    git(&root, &["init", "-q"]);
    let long = "    n += 1;\n".repeat(70);
    let c = format!("pub fn long() -> u32 {{\n    let mut n = 0;\n{long}    n\n}}\n");
    for (krate, text) in [
        ("a", "pub fn f() {}\n"),
        ("b", "pub fn f() {}\n"),
        ("c", &c),
    ] {
        fs::create_dir_all(root.join(format!("crates/{krate}/src"))).expect("src");
        fs::write(root.join(format!("crates/{krate}/src/lib.rs")), text).expect("lib");
    }
    let lock = Command::new("cargo")
        .args(["generate-lockfile", "--offline"])
        .current_dir(&root)
        .output()
        .expect("cargo runs");
    assert!(lock.status.success(), "{lock:?}");
    git(&root, &["add", "-A"]);
    git(&root, &["commit", "-q", "-m", "base"]);
    let base = git(&root, &["rev-parse", "HEAD"]);
    (root, base)
}

fn log(root: &Path, gate: &str) -> String {
    fs::read_to_string(root.join(format!("target/gatekeeper/{gate}.log"))).expect("log")
}

fn change(root: &Path, file: &str) {
    git(root, &["checkout", "-q", "."]);
    let path = root.join(file);
    let old = fs::read_to_string(&path).unwrap_or_default();
    let mark = if file.starts_with("crates/") {
        "//"
    } else {
        "#"
    };
    fs::write(&path, format!("{old}\n{mark} changed\n")).expect("change");
}

#[test]
fn rust_gates_run_on_the_crates_a_change_reaches_and_on_their_dependents() {
    let (root, base) = rust_workspace("rust-scoped", &format!("{RUST}{SCOPE}"));
    let check = |gate: &str, env: &[(&str, &str)]| {
        let (code, out) = gk(&root, &["check", "--base", &base, "--gate", gate], env);
        (code, out)
    };
    change(&root, "crates/b/src/lib.rs");
    for gate in ["rust/clippy", "rust/complexity", "rust/dead-code"] {
        let (code, out) = check(gate, &[]);
        assert_eq!(code, 0, "{out}");
        assert!(
            out.contains("scope: 1 affected projects: crates/b"),
            "{out}"
        );
        assert!(out.contains("      selected: crates/b\n"), "{out}");
    }
    let clippy = log(&root, "rust-clippy");
    assert!(
        clippy.contains("cargo clippy -p b --all-features"),
        "{clippy}"
    );
    assert!(clippy.contains("cargo clippy -p b --tests"), "{clippy}");
    change(&root, "crates/a/src/lib.rs");
    let (code, out) = check("rust/clippy", &[]);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("      selected: crates/a crates/b\n"), "{out}");
    let clippy = log(&root, "rust-clippy");
    assert!(
        clippy.contains("cargo clippy -p a -p b --all-features"),
        "{clippy}"
    );
    let (code, out) = check("rust/complexity", &[]);
    assert_eq!(code, 0, "crate c is not linted: {out}");
    let (code, out) = check("local/unit", &[]);
    assert_eq!(code, 0, "{out}");
    assert!(log(&root, "local-unit").contains("ran crates/a crates/b with -p a -p b\n"));
}

#[test]
fn rust_gates_widen_to_the_workspace_on_the_lockfile_the_root_manifest_a_push_or_all() {
    let (root, base) = rust_workspace("rust-widened", &format!("{RUST}{SCOPE}"));
    let check = |gate: &str| gk(&root, &["check", "--base", &base, "--gate", gate], &[]);
    for file in ["Cargo.lock", "Cargo.toml"] {
        change(&root, file);
        let (code, out) = check("rust/complexity");
        assert_eq!(code, 1, "{out}");
        let widened = format!("scope: every project: `{file}` is outside every project");
        assert!(out.contains(&widened), "{out}");
        assert!(
            out.contains("crates/c/src/lib.rs: fn long: over 60 lines"),
            "{out}"
        );
        let (code, out) = check("rust/clippy");
        assert_eq!(code, 0, "{out}");
        let clippy = log(&root, "rust-clippy");
        assert!(
            clippy.contains("cargo clippy -p a -p b -p c --all-features"),
            "{clippy}"
        );
    }
    git(&root, &["checkout", "-q", "."]);
    let all = ["ran crates/a crates/b crates/c with -p a -p b -p c\n"];
    for (args, env) in [
        (&["check", "--all", "--gate", "local/unit"][..], &[][..]),
        (&["check", "--gate", "local/unit"], &[]),
        (
            &["check", "--gate", "local/unit"],
            &[("GITHUB_ACTIONS", "true")],
        ),
    ] {
        let (code, out) = gk(&root, args, env);
        assert_eq!(code, 0, "{out}");
        assert!(out.contains("scope: every project: "), "{out}");
        assert!(
            log(&root, "local-unit").contains(all[0]),
            "{args:?} {env:?}"
        );
    }
}

#[test]
fn a_baseline_line_of_a_crate_the_run_did_not_reach_is_not_stale() {
    let (root, _) = rust_workspace("rust-baseline", &format!("{RUST}{SCOPE}"));
    fs::create_dir_all(root.join(".gatekeeper/baseline")).expect("baseline dir");
    fs::write(
        root.join(".gatekeeper/baseline/rust-complexity.txt"),
        "crates/c/src/lib.rs: fn long: over 60 lines\n",
    )
    .expect("baseline");
    git(&root, &["add", "-A"]);
    git(&root, &["commit", "-q", "-m", "baseline"]);
    let base = git(&root, &["rev-parse", "HEAD"]);
    change(&root, "crates/b/src/lib.rs");
    let args = ["check", "--base", &base, "--gate", "rust/complexity"];
    let (code, out) = gk(&root, &args, &[]);
    assert_eq!(code, 0, "{out}");
    assert!(!log(&root, "rust-complexity").contains("stale"), "{out}");
    fs::write(root.join("crates/c/src/lib.rs"), "pub fn short() {}\n").expect("fix c");
    let (code, out) = gk(&root, &args, &[]);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("stale: shrink the baseline"), "{out}");
}

#[test]
fn an_ignore_only_change_runs_only_the_cheap_core_gates_and_done_is_green() {
    let (root, base) = rust_workspace("ignore-only", &format!("{RUST}{SCOPE}"));
    fs::write(root.join("README.md"), "# readme\n").expect("readme");
    let (code, out) = gk(&root, &["check", "--base", &base], &NAMES);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("scope: 0 affected projects"), "{out}");
    let ran: Vec<&str> = out
        .lines()
        .filter(|l| l.starts_with("ok "))
        .filter_map(|l| l.split_whitespace().nth(1))
        .collect();
    assert_eq!(
        ran,
        ["core/docs", "core/hygiene", "core/pr-body", "core/rules"]
    );
    let skipped = "every changed file matches [scope] ignore";
    for gate in [
        "rust/clippy",
        "rust/complexity",
        "rust/dead-code",
        "rust/deny",
        "local/unit",
        "core/actionlint",
    ] {
        let line = out.lines().find(|l| l.contains(gate)).unwrap_or_default();
        assert!(line.starts_with("skip") && line.ends_with(skipped), "{out}");
    }
    let reports = root.join("reports");
    for leg in ["core", "local", "rust"] {
        fs::create_dir_all(reports.join(format!("gates-{leg}"))).expect("reports");
        fs::copy(
            root.join("target/gatekeeper/report.json"),
            reports.join(format!("gates-{leg}/report.json")),
        )
        .expect("copy");
    }
    let (code, done) = gk(&root, &["ci", "done", "--reports", "reports"], &[]);
    assert_eq!(code, 0, "{done}");
    fs::create_dir_all(root.join(".github/workflows")).expect("workflows");
    fs::write(root.join(".github/workflows/ci.yml"), "name: ci\n").expect("workflow");
    let (code, out) = gk(&root, &["check", "--base", &base], &NAMES);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("\nok    core/actionlint"), "{out}");
    assert!(out.contains("skip  rust/clippy"), "{out}");
}

#[test]
fn without_scope_a_projects_gate_runs_over_the_whole_workspace() {
    let (root, base) = rust_workspace("unscoped", RUST);
    change(&root, "README.md");
    let (code, out) = gk(
        &root,
        &["check", "--base", &base, "--gate", "local/unit"],
        &[],
    );
    assert_eq!(code, 0, "{out}");
    assert!(
        log(&root, "local-unit").contains("ran with --workspace\n"),
        "{out}"
    );
    let (code, out) = gk(
        &root,
        &["check", "--base", &base, "--gate", "rust/clippy"],
        &[],
    );
    assert_eq!(code, 0, "{out}");
    let clippy = log(&root, "rust-clippy");
    assert!(
        clippy.contains("cargo clippy --workspace --all-features"),
        "{clippy}"
    );
}

fn body_edit_repo(name: &str) -> PathBuf {
    let lint = "about = \"lint\"\nfix = \"none\"\nbudget_secs = 5\nrun = \"true\"\n";
    let names = "about = \"names\"\nfix = \"none\"\nbudget_secs = 5\nrun = \"test -f {pr-body}\"\n";
    let root = repo(
        name,
        &format!("{CONFIG}{LEGS}"),
        &[
            ("lint", lint),
            ("names", names),
            ("db", DB_LEG),
            ("seed", SEED_LEG),
        ],
    );
    fs::write(root.join("body.md"), "fixed body\n").expect("body");
    root
}

fn as_pr(root: &Path, action: &str, args: &[&str]) -> (i32, String) {
    let event = root.join(format!("{action}.json"));
    let payload = format!(
        r#"{{"action": "{action}", "pull_request": {{"head": {{"repo": {{"full_name": "o/r"}}}}}}}}"#
    );
    fs::write(&event, payload).expect("event");
    let event = event.to_string_lossy();
    let env = [
        ("GITHUB_ACTIONS", "true"),
        ("GITHUB_EVENT_NAME", "pull_request"),
        ("GITHUB_REF", "refs/pull/41/merge"),
        ("GITHUB_REPOSITORY", "o/r"),
        ("GITHUB_EVENT_PATH", &event),
    ];
    gk(root, args, &env)
}

const DONE: [&str; 6] = [
    "ci",
    "done",
    "--reports",
    "reports",
    "--verdict",
    "verdict.txt",
];

fn body_edit_reports(root: &Path) {
    let check = ["check", "--leg", "local", "--pr-body", "body.md"];
    let (code, out) = as_pr(root, "edited", &check);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("local/names"), "{out}");
    assert!(
        !out.contains("local/lint"),
        "a body edit runs no tree gate: {out}"
    );
    let reports = root.join("reports/gates-local");
    fs::create_dir_all(&reports).expect("reports");
    fs::copy(
        root.join("target/gatekeeper/report.json"),
        reports.join("report.json"),
    )
    .expect("copy");
}

#[test]
fn a_body_edit_plans_only_the_legs_of_gates_that_read_the_pr_body() {
    let root = body_edit_repo("ci-body-edit-plan");
    let (code, out) = as_pr(&root, "edited", &["ci", "plan"]);
    assert_eq!(code, 0, "{out}");
    assert_eq!(legs_of(&out), ["local"], "{out}");
    assert!(out.contains("\nbody-edit=true"), "{out}");
    let (_, full) = as_pr(&root, "synchronize", &["ci", "plan"]);
    assert_eq!(legs_of(&full), ["db", "local", "seed"], "{full}");
    assert!(full.contains("\nbody-edit=false"), "{full}");
}

#[test]
fn a_full_run_writes_its_verdict_and_a_body_edit_without_one_fails() {
    let root = body_edit_repo("ci-body-edit-none");
    body_edit_reports(&root);
    let (code, out) = as_pr(&root, "edited", &DONE);
    assert_eq!(code, 1, "no full verdict at the head never passes: {out}");
    assert!(
        out.contains("FAIL a body edit found no full run's verdict"),
        "{out}"
    );
    let (code, out) = as_pr(&root, "synchronize", &DONE);
    assert_eq!(code, 1, "{out}");
    let verdict = fs::read_to_string(root.join("verdict.txt")).expect("the full run writes it");
    assert!(verdict.starts_with("job db: no report ("), "{verdict}");
}

#[test]
fn a_body_edit_keeps_the_full_runs_other_failures_and_drops_its_own_gates() {
    let root = body_edit_repo("ci-body-edit-keep");
    body_edit_reports(&root);
    let verdict = root.join("verdict.txt");
    fs::write(&verdict, "local/names: failed\nlocal/lint: failed\n").expect("verdict");
    let (code, out) = as_pr(&root, "edited", &DONE);
    assert_eq!(code, 1, "a red full run stays red: {out}");
    assert!(out.contains("FAIL local/lint: failed"), "{out}");
    assert!(!out.contains("FAIL local/names"), "{out}");
    fs::write(&verdict, "local/names: failed\n").expect("verdict");
    let (code, out) = as_pr(&root, "edited", &DONE);
    assert_eq!(code, 0, "a body fix turns the head green: {out}");
}

#[derive(Clone, Debug, PartialEq)]
enum Value {
    Null,
    Bool(bool),
    Str(String),
}

impl Value {
    fn truthy(&self) -> bool {
        match self {
            Value::Null => false,
            Value::Bool(b) => *b,
            Value::Str(s) => !s.is_empty(),
        }
    }

    fn text(&self) -> String {
        match self {
            Value::Null => String::new(),
            Value::Bool(b) => b.to_string(),
            Value::Str(s) => s.clone(),
        }
    }
}

fn tokens(expr: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = expr.trim_start();
    while let Some(c) = rest.chars().next() {
        let len = if c == '\'' {
            rest[1..].find('\'').expect("closed string") + 2
        } else if ["==", "&&", "||"].iter().any(|op| rest.starts_with(op)) {
            2
        } else if "(),".contains(c) {
            1
        } else {
            rest.find(|c: char| !(c.is_alphanumeric() || c == '_' || c == '.'))
                .unwrap_or(rest.len())
        };
        assert!(len > 0, "unknown token at {rest}");
        out.push(rest[..len].to_string());
        rest = rest[len..].trim_start();
    }
    out
}

struct Eval<'a> {
    tokens: Vec<String>,
    at: usize,
    ctx: &'a [(&'a str, &'a str)],
}

impl Eval<'_> {
    fn next(&mut self) -> String {
        self.at += 1;
        self.tokens[self.at - 1].clone()
    }

    fn eat(&mut self, token: &str) -> bool {
        let hit = self.tokens.get(self.at).is_some_and(|t| t == token);
        self.at += usize::from(hit);
        hit
    }

    fn or(&mut self) -> Value {
        let mut left = self.and();
        while self.eat("||") {
            let right = self.and();
            left = if left.truthy() { left } else { right };
        }
        left
    }

    fn and(&mut self) -> Value {
        let mut left = self.eq();
        while self.eat("&&") {
            let right = self.eq();
            left = if left.truthy() { right } else { left };
        }
        left
    }

    fn eq(&mut self) -> Value {
        let left = self.primary();
        if self.eat("==") {
            return Value::Bool(left == self.primary());
        }
        left
    }

    fn primary(&mut self) -> Value {
        let token = self.next();
        if let Some(text) = token.strip_prefix('\'') {
            return Value::Str(text.trim_end_matches('\'').to_string());
        }
        if self.eat("(") {
            assert_eq!(token, "format", "only format() is used");
            let mut args = vec![self.or()];
            while self.eat(",") {
                args.push(self.or());
            }
            assert!(self.eat(")"), "format( closes");
            let template = args.remove(0).text();
            return Value::Str(args.iter().enumerate().fold(template, |s, (i, a)| {
                s.replace(&format!("{{{i}}}"), &a.text())
            }));
        }
        self.ctx
            .iter()
            .find(|(k, _)| *k == token)
            .map_or(Value::Null, |(_, v)| Value::Str((*v).to_string()))
    }
}

fn expand(template: &str, ctx: &[(&str, &str)]) -> String {
    let mut out = String::new();
    let mut rest = template;
    while let Some(start) = rest.find("${{") {
        out.push_str(&rest[..start]);
        let end = rest.find("}}").expect("closed expression");
        let mut eval = Eval {
            tokens: tokens(&rest[start + 3..end]),
            at: 0,
            ctx,
        };
        out.push_str(&eval.or().text());
        assert_eq!(eval.at, eval.tokens.len(), "whole expression read");
        rest = &rest[end + 2..];
    }
    out + rest
}

fn concurrency(path: &str) -> Vec<String> {
    let text = fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .join(path),
    )
    .expect("file");
    let mut lines = text.lines().skip_while(|l| *l != "concurrency:");
    let head = lines.next().expect("a concurrency block").to_string();
    std::iter::once(head)
        .chain(
            lines
                .take_while(|l| l.starts_with("  "))
                .map(str::to_string),
        )
        .collect()
}

#[test]
fn staging_pushes_share_one_uncancelled_group_main_and_schedule_run_alone_prs_cancel_the_older_head()
 {
    let block = concurrency(".github/workflows/ci.yml");
    assert_eq!(
        block,
        concurrency("docs/workflows.md"),
        "ci.yml copies the doc"
    );
    let field = |key: &str| {
        block
            .iter()
            .find_map(|l| l.trim().strip_prefix(key))
            .expect("field")
            .trim()
            .to_string()
    };
    let (group, cancel) = (field("group:"), field("cancel-in-progress:"));
    let run = |event: &str, ref_name: &str, run_id: &str, action: &str| {
        let ctx = [
            ("github.workflow", "ci"),
            ("github.event_name", event),
            ("github.ref_name", ref_name),
            ("github.run_id", run_id),
            ("github.event.action", action),
            ("github.event.pull_request.number", "42"),
        ];
        (expand(&group, &ctx), expand(&cancel, &ctx))
    };
    let staging = run("push", "staging", "101", "");
    assert_eq!(staging, ("ci-push-staging".into(), "false".into()));
    assert_eq!(
        run("push", "staging", "102", ""),
        staging,
        "one shared group"
    );
    assert_eq!(
        run("push", "main", "103", ""),
        ("ci-103".into(), "false".into())
    );
    assert_eq!(
        run("schedule", "staging", "104", ""),
        ("ci-104".into(), "false".into())
    );
    assert_eq!(
        run("pull_request", "42/merge", "105", "synchronize"),
        ("ci-pr-42-head".into(), "true".into())
    );
    assert_eq!(
        run("pull_request", "42/merge", "106", "edited"),
        ("ci-pr-42-body".into(), "true".into())
    );
}
