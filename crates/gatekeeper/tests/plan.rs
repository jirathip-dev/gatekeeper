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
    cmd.env_remove("GATEKEEPER_JOB_START");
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
}

const SHARDED: &str =
    "about = \"sharded\"\nfix = \"none\"\nbudget_secs = 5\nshards = 3\nrun = \"echo {shard}\"\n";
const DB_LEG: &str =
    "about = \"db\"\nfix = \"none\"\nbudget_secs = 5\nleg = \"db\"\nrun = \"true\"\n";
const SEED_LEG: &str =
    "about = \"seed\"\nfix = \"none\"\nbudget_secs = 5\nleg = \"seed\"\nrun = \"true\"\n";
const LEGS: &str =
    "\n[legs.db]\nplatform = \"linux\"\n\n[legs.seed]\nplatform = \"linux\"\nafter = \"db\"\n";

#[test]
fn shards_n_splits_a_gate_on_a_local_run_and_an_after_leg_runs_last() {
    let root = repo(
        "local-shards",
        &format!("{CONFIG}{LEGS}"),
        &[("unit", SHARDED), ("db", DB_LEG), ("seed", SEED_LEG)],
    );
    let (code, out) = gk(&root, &["check"], &[]);
    assert_eq!(code, 0, "{out}");
    assert!(
        out.contains("· legs db local 1/3 local 2/3 local 3/3 seed ·"),
        "{out}"
    );
    let (code, out) = gk(&root, &["check", "--leg", "local", "--shard", "2/3"], &[]);
    assert_eq!(code, 0, "{out}");
    let log = fs::read_to_string(root.join("target/gatekeeper/local-unit.log")).expect("log");
    assert!(log.contains("2/3\n"), "{log}");
    let (code, out) = gk(&root, &["check", "--leg", "local", "--shard", "2/4"], &[]);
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
        (&["check", "--ci", "--gate", "local/unit"], &[]),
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
fn an_ignore_only_change_runs_only_the_cheap_core_gates() {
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

const MACHETE: &str = "#!/bin/sh\necho \"$@\" > bin/args\nfor a in \"$@\"; do\n  case $a in --*) ;; *) [ -f \"$a/Cargo.toml\" ] || { echo \"found no Cargo.toml in $a\" >&2; exit 2; } ;; esac\ndone\n";

#[test]
fn dead_code_gives_cargo_machete_only_the_cargo_projects_of_a_mixed_workspace() {
    let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("machete-mixed");
    let to = root.to_string_lossy().into_owned();
    let case = "rust/dead-code/mixed-workspace";
    let (code, out) = gk(Path::new("."), &["fixture", case, "--to", &to], &[]);
    assert_eq!(code, 0, "{out}");
    let config = root.join(".gatekeeper/config.toml");
    let text = fs::read_to_string(&config).expect("config");
    fs::write(
        &config,
        format!("{text}\n[tools]\ncargo-machete = \"bin/fake\"\n"),
    )
    .expect("tools");
    fs::write(root.join(".gitignore"), "target/\ncache/\nbin/args\n").expect("ignore");
    fs::create_dir_all(root.join("bin")).expect("bin");
    let fake = root.join("bin/fake");
    fs::write(&fake, MACHETE).expect("fake machete");
    fs::set_permissions(&fake, fs::Permissions::from_mode(0o755)).expect("chmod");
    git(&root, &["init", "-q"]);
    git(&root, &["add", "-A"]);
    git(&root, &["commit", "-q", "-m", "base"]);
    let base = git(&root, &["rev-parse", "HEAD"]);
    let gate = ["check", "--gate", "rust/dead-code"];
    let (code, out) = gk(&root, &[&gate[..], &["--all"]].concat(), &[]);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("selected: apps/web crates/a\n"), "{out}");
    let args = fs::read_to_string(root.join("bin/args")).expect("machete ran");
    assert_eq!(args, "--with-metadata crates/a\n");
    fs::remove_file(root.join("bin/args")).expect("reset");
    fs::write(root.join("apps/web/index.js"), "").expect("change web");
    let (code, out) = gk(&root, &[&gate[..], &["--base", &base]].concat(), &[]);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("selected: apps/web\n"), "{out}");
    assert!(
        !root.join("bin/args").exists(),
        "machete ran on no cargo project"
    );
}
