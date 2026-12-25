use gatekeeper_engine::repo::Memory;
use gatekeeper_engine::selftest::{self, Bench};
use gatekeeper_model::{Gate, GateId, Host, PackId, Platform};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::shell::Shell;
use gatekeeper_engine::Result;
use gatekeeper_engine::programs::{Call, Ended, Host as Machine, Programs};
use std::fs::File;
use std::process::Output;
use std::time::{Duration, Instant};

fn always_passing(name: &str) -> Gate {
    let file =
        toml::from_str("about = \"passes\"\nfix = \"none\"\nbudget_secs = 5\nrun = \"true\"\n");
    let pack = toml::from_str("about = \"core\"\nplatform = \"linux\"\n");
    let id = GateId::new(PackId::Core, name).expect("id");
    Gate::from_file(id, file.expect("gate file"), &pack.expect("pack file")).expect("gate")
}

fn fixture_cases(gate: &str) -> (usize, usize) {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packs/core/fixtures");
    let entries = fs::read_dir(dir.join(gate)).expect("fixtures").flatten();
    let cases: Vec<PathBuf> = entries.map(|e| e.path()).filter(|p| p.is_dir()).collect();
    let passing = cases.iter().filter(|c| c.join("passes").exists()).count();
    (cases.len(), passing)
}

fn out(name: &str) -> (PathBuf, Bench) {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let bench = Bench {
        host: Host::Lane,
        platform: Platform::Linux,
        cache: dir.join("cache"),
        tools: BTreeMap::new(),
        programs: Arc::new(Shell::default()),
        checkout: |_, dir| Arc::new(Memory::at(dir)),
    };
    (dir.join("selftest"), bench)
}

#[test]
fn a_gate_with_no_failing_case_fails_selftest() {
    let (out, bench) = out("selftest-uncovered");
    let result = selftest::gate(&always_passing("uncovered"), &out, &bench).expect("selftest");
    assert_eq!(result.cases, 0);
    assert!(
        result
            .problems
            .iter()
            .any(|p| p == "no failing fixture case"),
        "{:?}",
        result.problems
    );
}

#[test]
fn a_gate_that_passes_a_case_meant_to_fail_fails_selftest() {
    let (out, bench) = out("selftest-lenient");
    let result = selftest::gate(&always_passing("pr-body"), &out, &bench).expect("selftest");
    let (cases, passing) = fixture_cases("pr-body");
    assert_eq!(result.cases, cases);
    assert_eq!(
        result.problems.len(),
        cases - passing,
        "{:?}",
        result.problems
    );
    assert!(
        result
            .problems
            .iter()
            .all(|p| p.ends_with("passed; it must fail"))
    );
}

#[test]
fn a_macos_gate_on_a_linux_host_fails_every_case_with_needs_macos_and_the_any_platform_token_lint_runs()
 {
    let (out, bench) = out("selftest-needs-macos");
    let results = selftest::run(&[PackId::Swift], &bench, &out, &mut |_| {}).expect("selftest");
    for r in &results {
        let name = r.id.to_string();
        if name == "swift/tokens" {
            assert!(r.problems.is_empty(), "{name}: {:?}", r.problems);
            continue;
        }
        assert!(r.cases > 0, "{name}");
        assert!(
            r.problems
                .iter()
                .any(|p| p.starts_with("clean: failed") && p.contains("needs macos")),
            "{name}: {:?}",
            r.problems
        );
    }
    assert_eq!(results.len(), 3);
}

fn head_of(cx: &gatekeeper_engine::run::RunCtx) -> String {
    cx.repo.head().expect("head")
}

#[test]
fn a_case_env_file_fills_the_typed_names_and_head() {
    let (out, bench) = out("selftest-typed");
    let gate = always_passing("hygiene");
    let base = selftest::pack_base(&gate, &out, &bench).expect("base");
    let cx = selftest::case_ctx(&base, (&gate, Some("name-in-tree")), &out, &bench).expect("case");
    assert_eq!(
        cx.facts
            .names
            .as_ref()
            .map(gatekeeper_model::PrivateNames::count),
        Some(1)
    );
    assert_eq!(cx.facts.head.as_deref(), Some(head_of(&cx).as_str()));
    assert_eq!(cx.config.integration, "main");
    let none =
        selftest::case_ctx(&base, (&gate, Some("list-missing")), &out, &bench).expect("case");
    assert!(none.facts.names.is_none());
    let file =
        selftest::case_ctx(&base, (&gate, Some("shared-names")), &out, &bench).expect("case");
    assert_eq!(
        file.facts
            .names
            .as_ref()
            .map(gatekeeper_model::PrivateNames::count),
        Some(4)
    );
    assert!(!file.root.join("names").exists());
}

#[test]
fn an_empty_head_in_the_env_file_is_the_case_commit() {
    let (out, bench) = out("selftest-head");
    let gate = always_passing("pr-body");
    let base = selftest::pack_base(&gate, &out, &bench).expect("base");
    let cx =
        selftest::case_ctx(&base, (&gate, Some("names-the-head")), &out, &bench).expect("case");
    assert_eq!(cx.facts.head.as_deref(), Some(head_of(&cx).as_str()));
    assert!(cx.facts.names.is_none());
    assert!(cx.pr_body.is_some());
}

fn crashed(path: &Path) -> bool {
    if !path.is_dir() {
        return fs::read_to_string(path).is_ok_and(|t| t.contains("crash"));
    }
    let mut inside = fs::read_dir(path).expect("inputs").flatten();
    inside.any(|e| crashed(&e.path()))
}

fn fuzz(args: &[String], cwd: &Path, env: &BTreeMap<String, String>) -> (i32, String) {
    let missing = env.get("FAKE_MISSING").map_or("", String::as_str);
    let args = strs(args);
    if args[0] != "+nightly" || missing == "nightly" {
        return (1, "error: toolchain 'nightly' is not installed\n".into());
    }
    let (verb, rest) = match args[1..] {
        ["--version"] => return (0, "cargo 1.99.0-nightly\n".into()),
        ["fuzz", ..] if missing == "cargo-fuzz" => {
            return (101, "error: no such command: `fuzz`\n".into());
        }
        ["fuzz", "--version"] => return (0, "cargo-fuzz 0.13.1\n".into()),
        ["fuzz", verb, "--fuzz-dir", _, ref rest @ ..] => (verb, rest),
        _ => panic!("cargo {args:?}"),
    };
    let (target, rest) = rest.split_first().expect("a target");
    let ours = rest.iter().position(|a| *a == "--").unwrap_or(rest.len());
    let (inputs, flags) = rest.split_at(ours);
    let flag = |name: &str| flags.iter().find_map(|f| f.strip_prefix(name));
    if verb == "tmin" {
        if env.get("FAKE_TMIN").is_some_and(|t| t == "fail") {
            return (1, String::new());
        }
        let to = flag("-exact_artifact_path=").expect("a path");
        fs::write(cwd.join(to), "crash\n").expect("minimized");
        return (0, String::new());
    }
    let prefix = flag("-artifact_prefix=");
    let cap = env.get("FAKE_CAP").map_or("300", String::as_str);
    let given = flag("-max_total_time=").unwrap_or_default();
    if prefix.is_some() && given != cap {
        let said = format!("fake: -max_total_time={given}, wanted {cap}\n");
        return (2, said);
    }
    if !inputs.iter().any(|i| crashed(&cwd.join(i))) {
        return (0, String::new());
    }
    if let Some(prefix) = prefix {
        let raw = format!("crash, not minimized {target}\n");
        fs::write(cwd.join(format!("{prefix}crash-1")), raw).expect("crash");
    }
    let said = format!("==1== ERROR: libFuzzer: deadly signal in {target}\n");
    (77, said)
}

#[test]
fn the_rust_fuzz_gate_passes_every_case_and_keeps_tonights_new_crash() {
    let (out, mut bench) = out("selftest-fuzz");
    bench.programs = Arc::new(Shell {
        fakes: vec![("cargo", fuzz)],
        ..Shell::default()
    });
    let config = toml::from_str("packs = [\"rust\"]\nintegration = \"main\"\npin = \"checkout\"\n");
    fs::create_dir_all(&out).expect("out");
    let gates =
        gatekeeper_engine::packs::configured(&config.expect("config"), &out).expect("gates");
    let fuzz = gates
        .iter()
        .find(|g| g.id.name() == "fuzz")
        .expect("rust/fuzz");
    assert_eq!(fuzz.when, gatekeeper_model::When::Nightly);
    let result = selftest::gate(fuzz, &out, &bench).expect("selftest");
    assert!(result.problems.is_empty(), "{:?}", result.problems);
    assert_eq!(result.cases, 11);
    let case = out.join("rust/fuzz/rotation-picks-beta");
    let kept = case.join("target/gatekeeper/files/fuzz-crashes/target/fuzz-crashes/beta/crash-1");
    assert_eq!(fs::read_to_string(kept).expect("kept input"), "crash\n");
}

fn mutants(args: &[String], cwd: &Path, env: &BTreeMap<String, String>) -> (i32, String) {
    let fake = |name: &str| env.get(name).map_or("", String::as_str);
    if args[0] != "mutants" || fake("FAKE_MISSING") == "cargo-mutants" {
        return (101, format!("error: no such command: `{}`\n", args[0]));
    }
    if args[1] == "--version" {
        let version = env.get("FAKE_VERSION").map_or("27.1.0", |v| v);
        return (0, format!("cargo-mutants {version}\n"));
    }
    let ["--no-shuffle", "--output", out, "--file", _, ..] = &strs(&args[1..])[..] else {
        return (1, format!("fake: unknown arguments {args:?}\n"));
    };
    let lists = Path::new(out).join("mutants.out");
    fs::create_dir_all(&lists).expect("lists");
    for list in ["caught.txt", "missed.txt", "timeout.txt", "unviable.txt"] {
        let text = fs::read(cwd.join("fake").join(list)).unwrap_or_default();
        fs::write(lists.join(list), text).expect("list");
    }
    match fake("FAKE_EXIT") {
        "" if fs::read(lists.join("missed.txt")).is_ok_and(|m| !m.is_empty()) => (2, String::new()),
        "" => (0, String::new()),
        code => (
            code.parse().expect("a code"),
            format!("fake: exit {code}\n"),
        ),
    }
}

fn strs(args: &[String]) -> Vec<&str> {
    args.iter().map(String::as_str).collect()
}

struct Soon(Shell);

impl Programs for Soon {
    fn start(&self, call: &Call, log: &mut File, deadline: Instant) -> Result<Ended> {
        if !call.env.iter().any(|(k, _)| k == "FAKE_SLOW") {
            return self.0.start(call, log, deadline);
        }
        assert!(deadline > self.now() + Duration::from_secs(1), "the cap");
        let mut wait = Duration::from_millis(50);
        loop {
            let ended = Machine.start(call, log, Machine.now() + wait)?;
            let started = fs::read_to_string(call.cwd.join("mutants-child.pid"));
            if ended != Ended::Timeout || started.is_ok_and(|pid| pid.ends_with('\n')) {
                return Ok(ended);
            }
            wait *= 2;
        }
    }

    fn output(&self, call: &Call) -> Result<Output> {
        self.0.output(call)
    }

    fn now(&self) -> Instant {
        self.0.now()
    }
}

#[test]
fn the_rust_mutants_gate_passes_every_case_and_leaves_no_child_at_the_cap() {
    let (out, mut bench) = out("selftest-mutants");
    bench.programs = Arc::new(Soon(Shell {
        fakes: vec![("cargo", mutants)],
        ..Shell::default()
    }));
    let config = toml::from_str("packs = [\"rust\"]\nintegration = \"main\"\npin = \"checkout\"\n");
    fs::create_dir_all(&out).expect("out");
    let gates =
        gatekeeper_engine::packs::configured(&config.expect("config"), &out).expect("gates");
    let mutants = gates
        .iter()
        .find(|g| g.id.name() == "mutants")
        .expect("rust/mutants");
    let result = selftest::gate(mutants, &out, &bench).expect("selftest");
    assert!(result.problems.is_empty(), "{:?}", result.problems);
    assert_eq!(result.cases, 10);
    let pid = out.join("rust/mutants/cap-reached/mutants-child.pid");
    let pid = fs::read_to_string(pid).expect("the fake started its child");
    let ps = std::process::Command::new("ps")
        .args(["-o", "stat=", "-p", pid.trim()])
        .output()
        .expect("ps");
    let stat = String::from_utf8_lossy(&ps.stdout);
    assert!(
        stat.trim().is_empty() || stat.trim().starts_with('Z'),
        "the cargo child {} outlived the gate: {stat}",
        pid.trim()
    );
}

#[test]
fn the_core_arch_gate_passes_every_case_seams_included() {
    let (out, bench) = out("selftest-arch");
    let config = toml::from_str("packs = [\"core\"]\nintegration = \"main\"\npin = \"checkout\"\n");
    fs::create_dir_all(&out).expect("out");
    let gates =
        gatekeeper_engine::packs::configured(&config.expect("config"), &out).expect("gates");
    let arch = gates
        .iter()
        .find(|g| g.id.name() == "arch")
        .expect("core/arch");
    let result = selftest::gate(arch, &out, &bench).expect("selftest");
    assert!(result.problems.is_empty(), "{:?}", result.problems);
    let (cases, _) = fixture_cases("arch");
    assert_eq!(result.cases, cases);
}

#[test]
fn the_core_shrink_list_gate_passes_every_case() {
    let (out, bench) = out("selftest-shrink-list");
    let config = toml::from_str("packs = [\"core\"]\nintegration = \"main\"\npin = \"checkout\"\n");
    fs::create_dir_all(&out).expect("out");
    let gates =
        gatekeeper_engine::packs::configured(&config.expect("config"), &out).expect("gates");
    let gate = gates
        .iter()
        .find(|g| g.id.name() == "shrink-list")
        .expect("core/shrink-list");
    let result = selftest::gate(gate, &out, &bench).expect("selftest");
    assert!(result.problems.is_empty(), "{:?}", result.problems);
    let (cases, _) = fixture_cases("shrink-list");
    assert_eq!(result.cases, cases);
}
