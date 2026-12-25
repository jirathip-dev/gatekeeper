use crate::common;
use crate::shell::Fake;
use crate::support::{CONFIG, Root, executable, folder, git, gk_with, real_gk, repo, write};
use serde_json::json;
use std::collections::BTreeMap;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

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

const LISTED: &str = "about = \"builds per project\"\nfix = \"none\"\nbudget_secs = 5\nprojects = [\"crates/*\"]\npaths = [\"ci/**\"]\nrun = \"echo built {projects}\"\n";

#[test]
fn bug_302_a_projects_gate_widens_only_on_the_outside_files_its_paths_list() {
    let config = format!("{CONFIG}\n[scope]\ngraphs = [\"cargo\"]\n");
    let root = repo("listed", &config, &[("unit", UNIT), ("build", LISTED)]);
    workspace(&root);
    fs::create_dir_all(root.join("ci")).expect("ci");
    fs::write(root.join("ci/build.sh"), "").expect("ci file");
    git(&root, &["init", "-q"]);
    git(&root, &["add", "-A"]);
    git(&root, &["commit", "-q", "-m", "base"]);
    let base = git(&root, &["rev-parse", "HEAD"]);
    fs::write(root.join("README.md"), "").expect("readme");
    let (code, out) = gk(&root, &["check", "--base", &base], &[]);
    assert_eq!(code, 0, "{out}");
    let build = out
        .lines()
        .find(|l| l.contains("local/build"))
        .unwrap_or_default();
    assert!(build.starts_with("skip"), "{out}");
    assert!(
        build.ends_with("no affected project matches its projects"),
        "{out}"
    );
    assert!(out.contains("\nok    local/unit"), "{out}");
    let log = fs::read_to_string(root.join("target/gatekeeper/local-unit.log")).expect("log");
    assert!(log.contains("ran crates/a crates/b crates/c\n"), "{log}");
    fs::write(root.join("crates/c/lib.rs"), "").expect("change c");
    let (code, out) = gk(&root, &["check", "--base", &base], &[]);
    assert_eq!(code, 0, "{out}");
    let log = fs::read_to_string(root.join("target/gatekeeper/local-build.log")).expect("log");
    assert!(log.contains("built crates/c\n"), "{log}");
    fs::write(root.join("ci/build.sh"), "echo\n").expect("listed");
    let (code, out) = gk(&root, &["check", "--base", &base], &[]);
    assert_eq!(code, 0, "{out}");
    let log = fs::read_to_string(root.join("target/gatekeeper/local-build.log")).expect("log");
    assert!(log.contains("built crates/a crates/b crates/c\n"), "{log}");
}

const CRATES: &str = "about = \"unit tests of the affected crates\"\nfix = \"none\"\nbudget_secs = 5\nprojects = [\"crates/*\"]\nrun = \"echo ran {projects} with {cargo-packages}\"\n";
const RUST: &str = "packs = [\"core\", \"rust\"]\nintegration = \"staging\"\npin = \"checkout\"\n\n[tools]\ncargo-machete = \"bin/fake\"\nactionlint = \"bin/fake\"\n";
const SCOPE: &str = "\n[scope]\ngraphs = [\"cargo\"]\nignore = [\"**/*.md\", \"docs/**\", \".github/workflows/**\"]\n";
const NAMES: [(&str, &str); 1] = [("DROVER_PRIVATE_NAMES", "no-such-name-here")];

const LOCK: &str = "version = 4\n\n[[package]]\nname = \"a\"\nversion = \"0.0.0\"\n\n[[package]]\nname = \"b\"\nversion = \"0.0.0\"\ndependencies = [\n \"a\",\n]\n\n[[package]]\nname = \"c\"\nversion = \"0.0.0\"\n";

const CARGO: [(&str, Fake); 2] = [("cargo", |_, _, _| (0, String::new())), ("env", clippy)];

fn clippy(args: &[String], cwd: &Path, _: &BTreeMap<String, String>) -> (i32, String) {
    let named = args.windows(2).filter(|w| w[0] == "-p");
    let mut named: Vec<&str> = named.map(|w| w[1].as_str()).collect();
    if named.is_empty() {
        named = vec!["a", "b", "c"];
    }
    let mut said = String::new();
    for krate in named {
        let file = format!("crates/{krate}/src/lib.rs");
        let text = fs::read_to_string(cwd.join(&file)).expect("lib");
        if text.lines().count() > 60 {
            let name = text.lines().next().expect("a line");
            let span = json!({"file_name": file, "line_start": 1, "text": [{"text": name}]});
            let line = json!({"reason": "compiler-message", "message": {
                "message": format!("this function has too many lines ({}/60)", 73),
                "code": {"code": "clippy::too_many_lines"},
                "spans": [span],
            }});
            said.push_str(&(line.to_string() + "\n"));
        }
    }
    (0, said)
}

fn gk(root: &Root, args: &[&str], env: &[(&str, &str)]) -> (i32, String) {
    gk_with(root, args, env, &CARGO)
}

#[test]
fn a_real_clippy_names_the_long_function_the_stand_in_names() {
    let (root, _) = rust_workspace("rust-real-clippy", RUST);
    let args = ["check", "--gate", "rust/complexity"];
    let found = |(code, out): (i32, String)| {
        assert_eq!(code, 1, "{out}");
        let long = out.lines().filter(|l| l.contains(": fn "));
        long.map(str::to_owned).collect::<Vec<_>>()
    };
    let real = found(gk_with(&root, &args, &[], &[]));
    assert_eq!(real, ["      crates/c/src/lib.rs: fn long: over 60 lines"]);
    assert_eq!(found(gk(&root, &args, &[])), real);
}

fn rust_workspace(name: &str, config: &str) -> (Root, String) {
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
    fs::write(root.join("Cargo.lock"), LOCK).expect("lock");
    git(&root, &["add", "-A"]);
    git(&root, &["commit", "-q", "-m", "base"]);
    let base = git(&root, &["rev-parse", "HEAD"]);
    (root, base)
}

fn log(root: &Path, gate: &str) -> String {
    fs::read_to_string(root.join(format!("target/gatekeeper/{gate}.log"))).expect("log")
}

fn change(root: &Root, file: &str) {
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
fn bug_322_dead_code_gives_cargo_machete_only_the_cargo_projects_of_a_mixed_workspace() {
    let root = folder("machete-mixed");
    let to = root.to_string_lossy().into_owned();
    let case = "rust/dead-code/mixed-workspace";
    let (code, out) = gk(&root, &["fixture", case, "--to", &to], &[]);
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

fn pub_case(name: &str, at: &str) -> Root {
    let root = folder(name);
    let to = root.join(if at.contains("rust") { "rust" } else { "" });
    let to = to.to_string_lossy().into_owned();
    let case = "rust/dead-code/pub-no-other-crate";
    let (code, out) = gk(&root, &["fixture", case, "--to", &to], &[]);
    assert_eq!(code, 0, "{out}");
    let config = format!("{RUST}\n[rust]\nmanifest = \"{at}Cargo.toml\"\n");
    write(&root, ".gatekeeper/config.toml", &config);
    write(&root, "bin/fake", "#!/bin/sh\nexit 0\n");
    executable(&root.join("bin/fake"));
    root
}

fn committed(git: impl Fn(&[&str]) -> String) {
    git(&["init", "-q"]);
    git(&["add", "-A"]);
    git(&["commit", "-q", "-m", "base"]);
}

const DEAD_CODE: [&str; 3] = ["check", "--gate", "rust/dead-code"];
const HELPER: &str = "crates/a/src/lib.rs: pub fn helper: no other crate names it";

#[test]
fn the_pub_scan_reads_the_workspace_however_the_config_spells_its_manifest() {
    for (i, at) in ["", "./", "././", "rust/", "./rust/", "rust/../rust//"]
        .into_iter()
        .enumerate()
    {
        let root = pub_case(&format!("manifest-{i}"), at);
        committed(|args| git(&root, args));
        let (code, out) = gk(&root, &DEAD_CODE, &[]);
        assert_eq!(code, 1, "{at}: {out}");
        assert!(out.contains(HELPER), "{at}: {out}");
        assert!(!out.contains("pub fn api"), "{at}: {out}");
    }
}

#[test]
fn the_pub_scan_reads_a_workspace_that_is_a_submodule_of_the_real_git() {
    let root = pub_case("manifest-submodule", "rust/");
    committed(|args| common::git(&root.join("rust"), args));
    committed(|args| common::git(&root, args));
    let entry = common::git(&root, &["ls-files", "-s", "rust"]);
    assert!(entry.starts_with("160000 "), "{entry}");
    let (code, out) = real_gk(&root, &DEAD_CODE, &[]);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains(&format!("rust/{HELPER}")), "{out}");
}

#[test]
fn the_pub_scan_fails_when_git_lists_no_source_of_the_workspace() {
    let root = pub_case("manifest-no-source", "rust/");
    write(&root, ".gitignore", "*.rs\n");
    committed(|args| git(&root, args));
    let (code, out) = gk(&root, &DEAD_CODE, &[]);
    assert_eq!(code, 1, "{out}");
    let none = "git lists no .rs file under this workspace";
    assert!(out.contains(none), "{out}");
}

#[test]
fn a_change_under_gatekeeper_widens_the_run_even_when_the_root_is_a_project() {
    let config = format!("{CONFIG}\n[scope]\ngraphs = [\"cargo\"]\nignore = [\"docs/**\"]\n");
    let root = repo("root-project", &config, &[("unit", UNIT)]);
    workspace(&root);
    fs::write(
        root.join("Cargo.toml"),
        "[package]\nname = \"top\"\n\n[workspace]\nmembers = [\"crates/*\"]\n",
    )
    .expect("root crate");
    git(&root, &["init", "-q"]);
    git(&root, &["add", "-A"]);
    git(&root, &["commit", "-q", "-m", "base"]);
    let base = git(&root, &["rev-parse", "HEAD"]);
    let gate = root.join(".gatekeeper/gates/unit.toml");
    fs::write(&gate, UNIT.replace("echo ran", "echo changed")).expect("gate");
    let (code, out) = gk(&root, &["check", "--base", &base], &[]);
    assert_eq!(code, 0, "{out}");
    let selected = "      selected: crates/a crates/b crates/c";
    assert!(out.contains(selected), "{out}");
    git(&root, &["checkout", "-q", "."]);
    fs::write(root.join("build.rs"), "fn main() {}\n").expect("root file");
    let (_, out) = gk(&root, &["check", "--base", &base], &[]);
    assert!(out.contains("scope: 1 affected projects: ."), "{out}");
}
