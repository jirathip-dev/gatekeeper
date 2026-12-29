use gatekeeper_engine::health::judge::{self, Evidence};
use gatekeeper_engine::health::{junit, rerun, spans};
use gatekeeper_engine::run::{self, RunCtx};
use gatekeeper_engine::selftest::each;
use gatekeeper_engine::{baseline, ci, plan};
use gatekeeper_model::{
    Case, Changed, Date, Ended, Filter, Flaky, Glob, Host, Millis, Plan, Report, RunKind, Runner,
    Secs, Sighting, TestId, TestsConfig, artifact,
};
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::SystemTime;

use crate::repo::{Root, git};
use crate::rng;
use crate::shell::{Fake, Shell};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Pure {
    #[serde(rename = "about")]
    _about: String,
    runner: Runner,
    #[serde(default = "here")]
    root: String,
    trigger: RunKind,
    runs: Vec<String>,
    #[serde(default)]
    slow: BTreeSet<TestId>,
    #[serde(default)]
    diff: String,
    #[serde(default)]
    head: BTreeMap<String, String>,
    #[serde(default)]
    krates: BTreeMap<String, String>,
    rerun: Vec<TestId>,
    only: String,
    #[serde(default)]
    findings: Vec<String>,
    #[serde(default)]
    warnings: Vec<String>,
    #[serde(default)]
    stale: BTreeSet<TestId>,
    #[serde(default)]
    flaky: Vec<Flaky>,
    #[serde(default = "today")]
    today: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Run {
    #[serde(rename = "about")]
    _about: String,
    gate: String,
    #[serde(default)]
    runs: Vec<String>,
    #[serde(default)]
    base: BTreeMap<String, String>,
    #[serde(default)]
    head: BTreeMap<String, String>,
    #[serde(default)]
    refused: Option<String>,
    #[serde(default)]
    calls: Vec<String>,
    #[serde(default)]
    fails: bool,
    #[serde(default)]
    log: Vec<String>,
    #[serde(default)]
    baseline: Option<String>,
    #[serde(default = "lane")]
    trigger: RunKind,
    #[serde(default)]
    written: Vec<String>,
    #[serde(default)]
    soak: Vec<Glob>,
}

fn here() -> String {
    ".".into()
}

fn today() -> String {
    "2026-11-26".into()
}

fn lane() -> RunKind {
    RunKind::Lane
}

fn dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/health")
}

fn cases<T: for<'de> Deserialize<'de>>(want_gate: bool) -> Vec<(String, T)> {
    let mut out = Vec::new();
    for entry in fs::read_dir(dir()).expect("tests/health") {
        let path = entry.expect("entry").path();
        let Ok(text) = fs::read_to_string(path.join("case.toml")) else {
            continue;
        };
        if text.contains("\ngate = ") != want_gate {
            continue;
        }
        let name = path
            .file_name()
            .expect("name")
            .to_string_lossy()
            .into_owned();
        let case = toml::from_str(&text).unwrap_or_else(|e| panic!("{name}: {e}"));
        out.push((name, case));
    }
    out
}

fn junit_file(name: &str) -> Vec<Case> {
    let text = fs::read_to_string(dir().join("_junit").join(name)).expect("junit");
    junit::read(&text).unwrap_or_else(|e| panic!("{name}: {}", e.0))
}

fn ids(cases: &[&Case]) -> Vec<TestId> {
    cases.iter().map(|c| c.id()).collect()
}

#[test]
fn each_pure_case_reruns_and_judges_as_its_folder_expects() {
    let mut seen = 0;
    for (name, case) in cases::<Pure>(false) {
        let runs: Vec<Vec<Case>> = case.runs.iter().map(|f| junit_file(f)).collect();
        let touched = spans::hunks(&case.diff);
        let tests = TestsConfig::default();
        let changed = spans::changed(&touched, &case.head, &case.krates, &tests);
        let e = Evidence {
            runs: &runs,
            changed: &changed,
            slow: &case.slow,
            flaky: &case.flaky,
            soak: &BTreeMap::new(),
            budget: Secs(2),
            kind: case.trigger,
            root: &case.root,
            today: case.today.parse().expect("today"),
        };
        let again = judge::rerun_set(runs.first().expect("a first run"), &e);
        assert_eq!(ids(&again), case.rerun, "{name}: the rerun set");
        assert_eq!(
            rerun::only(case.runner, &again),
            case.only,
            "{name}: {{only}}"
        );
        let verdict = judge::verdict(&e);
        assert_eq!(verdict.findings, case.findings, "{name}: findings");
        assert_eq!(verdict.warnings, case.warnings, "{name}: warnings");
        let stale: BTreeSet<TestId> = case.slow.difference(&verdict.kept).cloned().collect();
        assert_eq!(stale, case.stale, "{name}: stale");
        seen += 1;
    }
    assert_eq!(seen, 16);
}

#[test]
fn the_hunks_of_a_file_whose_name_git_quotes_are_its_own() {
    let diff = "+++ \"b/src/caf\\303\\251 \\\"x\\\".rs\"\t\n@@ -1 +2 @@\n+a\n+++ b/src/b c.rs\t\n@@ -1 +5,2 @@\n";
    let touched = spans::hunks(diff);
    let want = [
        ("src/b c.rs".to_owned(), BTreeSet::from([5, 6])),
        ("src/caf\u{e9} \"x\".rs".to_owned(), BTreeSet::from([2])),
    ];
    assert_eq!(touched, BTreeMap::from(want));
}

#[test]
fn bug_378_for_any_times_a_slow_test_the_pull_request_did_not_touch_never_fails_it() {
    let mut next = rng::rng();
    for _ in 0..500 {
        let (mut changed, mut slow) = (BTreeSet::new(), BTreeSet::new());
        let (mut first, mut again, mut want) = (Vec::new(), Vec::new(), Vec::new());
        for i in 0..next(8) {
            let mut run = || {
                let ms = [0, 1999, 2000, 2001, 5000][usize::try_from(next(5)).expect("usize")];
                passed("app", &format!("tests::t{i}"), ms)
            };
            let (one, two) = (run(), run());
            if next(3) == 0 {
                slow.insert(one.id());
            }
            if next(2) == 0 {
                let name = format!("t{i}");
                changed.insert(Changed::RustFn {
                    binary: "app".into(),
                    module: String::new(),
                    name,
                });
                if one.took.min(two.took) > Millis(2000) {
                    want.push(one.id());
                }
            }
            first.push(one);
            again.push(two);
        }
        let runs = [first, again];
        let e = Evidence {
            runs: &runs,
            changed: &changed,
            slow: &slow,
            flaky: &[],
            soak: &BTreeMap::new(),
            budget: Secs(2),
            kind: RunKind::PullRequest,
            root: ".",
            today: today().parse().expect("today"),
        };
        let found = judge::verdict(&e).findings;
        assert_eq!(found.len(), want.len(), "{runs:?} {changed:?}: {found:?}");
        for (line, id) in found.iter().zip(&want) {
            assert!(line.starts_with(&format!("over 2 s: {id} took ")), "{line}");
        }
    }
}

#[test]
fn bug_180_for_any_wiring_lines_only_the_wired_module_counts_as_changed() {
    let mut next = rng::rng();
    let krates = BTreeMap::from([("crates/app".to_owned(), "app".to_owned())]);
    let path = "crates/app/tests/it/main.rs".to_owned();
    for _ in 0..500 {
        let (mut wiring, mut want) = (Vec::new(), BTreeSet::new());
        for i in 0..next(8) {
            let vis = ["", "pub ", "pub(crate) "][usize::try_from(next(3)).expect("usize")];
            wiring.push(match next(4) {
                0 => "\n".to_owned(),
                1 => format!("{vis}use a::b{i};\n"),
                2 => format!("{vis}use a::{{\n    b{i},\n    c,\n}};\n"),
                _ => {
                    want.insert(Changed::RustFile {
                        binary: "app::it".into(),
                        module: format!("m{i}::"),
                    });
                    format!("{vis}mod m{i};\n")
                }
            });
        }
        let text = wiring.concat();
        let lines = u32::try_from(text.lines().count()).expect("u32");
        let text = text + "#[test]\nfn runs() {\n    b();\n}\n";
        let touched = BTreeMap::from([(path.clone(), (1..=lines).collect())]);
        let texts = BTreeMap::from([(path.clone(), text)]);
        let got = spans::changed(&touched, &texts, &krates, &TestsConfig::default());
        assert_eq!(got, want, "{texts:?}");
    }
}

#[test]
fn a_test_function_spans_its_attribute_to_its_own_closing_brace() {
    let text = "#[test]\nfn a(\n) {\n    b();\n}\nfn helper() {}\n#[test]\nfn c() {}\n";
    assert_eq!(
        spans::test_fns(text),
        [("a".to_owned(), 1..=5), ("c".to_owned(), 7..=8)]
    );
}

fn passed(class: &str, name: &str, ms: u64) -> Case {
    Case {
        class: class.into(),
        name: name.into(),
        took: Millis(ms),
        ended: Ended::Passed,
    }
}

#[test]
fn a_listed_test_stays_listed_down_to_half_the_budget() {
    let runs = [vec![
        passed("app", "half", 1000),
        passed("app", "faster", 999),
    ]];
    let slow: BTreeSet<TestId> = runs[0].iter().map(Case::id).collect();
    let e = Evidence {
        runs: &runs,
        changed: &BTreeSet::new(),
        slow: &slow,
        flaky: &[],
        soak: &BTreeMap::new(),
        budget: Secs(2),
        kind: RunKind::Lane,
        root: ".",
        today: today().parse().expect("today"),
    };
    assert_eq!(
        judge::verdict(&e).kept,
        BTreeSet::from([TestId("app half".into())])
    );
}

#[test]
fn a_rerun_names_its_files_once_and_runs_the_whole_line_past_200_tests() {
    let cases = [
        passed("src/b.test.ts", "one", 1),
        passed("src/a.test.ts", "one", 1),
        passed("src/b.test.ts", "two", 1),
    ];
    let again: Vec<&Case> = cases.iter().collect();
    assert_eq!(
        rerun::files(&again, "web/"),
        ["web/src/a.test.ts", "web/src/b.test.ts"]
    );
    let one = &cases[0];
    assert_eq!(
        rerun::only(Runner::Vitest, &vec![one; rerun::MOST]),
        "'src/b.test.ts'"
    );
    assert_eq!(rerun::only(Runner::Vitest, &vec![one; rerun::MOST + 1]), "");
}

#[test]
fn a_changed_file_is_the_binary_and_module_nextest_names() {
    let krates = BTreeMap::from([("crates/app".to_owned(), "app".to_owned())]);
    for (path, binary, module) in [
        ("src/lib.rs", "app", ""),
        ("src/main.rs", "app::bin/app", ""),
        ("src/bin/tool.rs", "app::bin/tool", ""),
        ("src/a/b.rs", "app", "a::b::"),
        ("tests/it.rs", "app::it", ""),
        ("tests/it/main.rs", "app::it", ""),
        ("tests/it/sub.rs", "app::it", "sub::"),
        ("tests/it/sub/mod.rs", "app::it", "sub::"),
    ] {
        let path = format!("crates/app/{path}");
        assert_eq!(spans::binary(&path, &krates).as_deref(), Some(binary));
        let text = "#[cfg(test)]\nmod tests {\n    const N: u32 = 1;\n}\n";
        let touched = BTreeMap::from([(path.clone(), BTreeSet::from([3]))]);
        let texts = BTreeMap::from([(path.clone(), text.to_owned())]);
        let want = Changed::RustFile {
            binary: binary.into(),
            module: module.into(),
        };
        let got = spans::changed(&touched, &texts, &krates, &TestsConfig::default());
        assert_eq!(got, BTreeSet::from([want]), "{path}");
    }
    assert_eq!(spans::binary("web/src/a.ts", &krates), None);
}

#[test]
fn a_changed_ts_test_file_counts_and_a_ts_source_or_swift_test_does_not() {
    let at = |path: &str| {
        let touched = BTreeMap::from([(path.to_owned(), BTreeSet::from([1]))]);
        let texts = BTreeMap::from([(path.to_owned(), "line\n".to_owned())]);
        spans::changed(&touched, &texts, &BTreeMap::new(), &TestsConfig::default())
    };
    assert_eq!(
        at("src/a.test.ts"),
        BTreeSet::from([Changed::TsFile("src/a.test.ts".into())])
    );
    assert_eq!(at("src/a.ts"), BTreeSet::new());
    assert_eq!(at("Tests/AppTests/ATests.swift"), BTreeSet::new());
}

#[test]
fn a_soak_file_of_either_runner_is_never_rerun_and_always_a_finding() {
    let soak = BTreeMap::from([
        ("app::perf".to_owned(), "tests/perf.rs".to_owned()),
        (
            "web/src/a.test.ts".to_owned(),
            "web/src/a.test.ts".to_owned(),
        ),
    ]);
    let changed = BTreeSet::from([
        Changed::RustFile {
            binary: "app::perf".into(),
            module: String::new(),
        },
        Changed::TsFile("web/src/a.test.ts".into()),
    ]);
    for (class, file) in [
        ("app::perf", "tests/perf.rs"),
        ("src/a.test.ts", "web/src/a.test.ts"),
    ] {
        let runs = [vec![passed(class, "runs", 1)]];
        let e = Evidence {
            runs: &runs,
            changed: &changed,
            slow: &BTreeSet::new(),
            flaky: &[],
            soak: &soak,
            budget: Secs(2),
            kind: RunKind::Lane,
            root: "web",
            today: today().parse().expect("today"),
        };
        assert_eq!(ids(&judge::rerun_set(&runs[0], &e)), []);
        assert_eq!(
            judge::verdict(&e).findings,
            [format!(
                "soak: {class} runs ran here, but {file} is a [tests] soak file: it runs in a nightly gate only"
            )]
        );
    }
}

#[test]
fn junit_files_of_both_runners_read_every_case() {
    let nextest = junit_file("nextest.xml");
    let vitest = junit_file("vitest.xml");
    assert_eq!(nextest.len(), 4);
    assert_eq!(vitest.len(), 4);
    let failed = |cases: &[Case]| {
        let f = cases.iter().filter(|c| c.ended == Ended::Failed);
        f.map(Case::id).collect::<Vec<_>>()
    };
    assert_eq!(
        failed(&nextest),
        [TestId("demo-app tests::fails_on_purpose".into())]
    );
    assert_eq!(
        failed(&vitest),
        [TestId("src/board.test.ts board > sums & <counts>".into())]
    );
    assert!(junit::read("<html></html>").is_err());
}

#[test]
fn a_report_is_of_the_run_that_printed_its_id_or_that_it_wrote_this_file() {
    let (at, one) = (Path::new("/a/j.xml"), "<testsuites uuid=\"1a\">");
    let of = |runner, junit: &str, said: &str| junit::is_of(runner, (junit, at), said);
    let wrote = "JUNIT report written to /a/j.xml";
    let echoed = format!("$ sh -c : Nextest run ID 1a with nextest profile: ci; {wrote}");
    assert!(of(Runner::Nextest, one, &announced("1a")) && of(Runner::Vitest, one, wrote));
    assert!(!of(Runner::Nextest, &one.replace("1a", ""), &announced("")));
    let other = "JUNIT report written to /j.xml";
    for said in ["", "1a", &echoed, &announced("1ab"), other] {
        let by = [Runner::Nextest, Runner::Vitest].map(|runner| of(runner, one, said));
        assert_eq!(by, [false, false], "{said}");
    }
}

fn announced(id: &str) -> String {
    format!(
        "\u{1b}[32;1m Nextest run\u{1b}[0m ID \u{1b}[1m{id}\u{1b}[0m with nextest profile: \u{1b}[1mci\u{1b}[0m\n"
    )
}

fn lay_out(root: &Path, files: &BTreeMap<String, String>) {
    for (path, text) in files {
        let path = root.join(path);
        fs::create_dir_all(path.parent().expect("parent")).expect("dir");
        fs::write(path, text).expect("file");
    }
}

fn repo(name: &str, case: &Run) -> (Root, String) {
    let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("health")
        .join(name);
    let root = Root::at(&root);
    fs::remove_dir_all(&root).ok();
    fs::create_dir_all(&root).expect("root");
    lay_out(&root, &case.base);
    git(&root, &["init", "-q"]);
    git(&root, &["add", "-A"]);
    git(&root, &["commit", "-q", "--allow-empty", "-m", "base"]);
    let sha = git(&root, &["rev-parse", "HEAD"]);
    lay_out(&root, &case.head);
    fs::create_dir_all(root.join(".gatekeeper/gates")).expect("gates");
    fs::write(root.join(".gatekeeper/gates/test.toml"), &case.gate).expect("gate");
    fs::copy(dir().join("_runner.sh"), root.join("runner.sh")).expect("runner");
    for (n, file) in (1..).zip(&case.runs) {
        fs::copy(
            dir().join("_junit").join(file),
            root.join(format!("run{n}.xml")),
        )
        .expect("run");
    }
    (root, sha)
}

fn written_by_done(
    plan: &Plan,
    root: &Path,
    report: &Report,
    (sha, today): (&str, Date),
) -> Vec<String> {
    let job = &plan.jobs[0];
    let reports = root.join("reports").join(artifact(&job.leg, job.shard));
    fs::create_dir_all(&reports).expect("reports");
    let json = serde_json::to_string(report).expect("json");
    fs::write(reports.join("report.json"), json).expect("report");
    let entry = root.join("entry");
    ci::done(plan, &root.join("reports"), (None, Some(&entry))).expect("done");
    let sighted: Vec<Sighting> = match fs::read_to_string(entry.join("flaky.json")) {
        Ok(t) => serde_json::from_str(&t).expect("flaky.json"),
        Err(_) => Vec::new(),
    };
    let mut written = Vec::new();
    for s in &sighted {
        let slug = gatekeeper_engine::health::flaky::slug(&s.test);
        let text = fs::read_to_string(entry.join(format!("flaky/{slug}.toml"))).expect("entry");
        let entry: Flaky = toml::from_str(&text).expect("an entry");
        assert_eq!(
            (&entry.test, entry.since),
            (&s.test, today),
            "{}",
            root.display()
        );
        assert_eq!((entry.sha.as_str(), entry.issue), (sha, None), "{text}");
        written.push(slug);
    }
    written
}

#[test]
fn a_timed_gate_runs_through_a_stand_in_runner_as_its_folder_expects() {
    let cases = cases::<Run>(true);
    each(&cases, |(name, case)| timed_case(name, case, runner));
    assert_eq!(cases.len(), 12);
}

#[test]
fn bug_481_a_report_the_file_clock_dates_before_its_run_is_read() {
    each(&cases::<Run>(true), |(name, case)| {
        timed_case(&format!("early-{name}"), case, early);
    });
}

fn early(args: &[String], cwd: &Path, env: &BTreeMap<String, String>) -> (i32, String) {
    let ran = runner(args, cwd, env);
    let junit = fs::File::open(cwd.join("target/nextest/ci/junit.xml")).expect("junit");
    junit.set_modified(SystemTime::UNIX_EPOCH).expect("mtime");
    ran
}

fn runner(args: &[String], cwd: &Path, _: &BTreeMap<String, String>) -> (i32, String) {
    let calls = fs::read_to_string(cwd.join("calls")).unwrap_or_default();
    let calls = calls + &args.join(" ") + "\n";
    fs::write(cwd.join("calls"), &calls).expect("calls");
    assert!(fs::File::open(cwd).expect("turn").try_lock().is_err());
    let run = cwd.join(format!("run{}.xml", calls.lines().count()));
    let to = cwd.join("target/nextest/ci");
    fs::create_dir_all(&to).expect("dir");
    let said = fs::read_to_string(run).expect("run");
    fs::write(to.join("junit.xml"), &said).expect("junit");
    let failed = said.contains("<failure");
    let id = said.split('"').skip_while(|p| !p.ends_with("uuid=")).nth(1);
    let id = id.expect("nextest's report has an id");
    (if failed { 100 } else { 0 }, announced(id))
}

fn lane_ctx(root: &Root, cache: &Path, runner: Fake) -> RunCtx {
    let mut cx = RunCtx::lane(root, cache);
    cx.repo = root.repo.clone();
    cx.programs = Arc::new(Shell {
        fakes: vec![("runner.sh", runner)],
        ..Shell::default()
    });
    cx
}

fn timed_case(name: &str, case: &Run, runner: Fake) {
    let (root, sha) = repo(name, case);
    let config = toml::from_str("packs = []\nintegration = \"staging\"\npin = \"checkout\"\n");
    let config = config.expect("config");
    let plan = plan::repo(&config, &root, &|_| Host::Lane, &Filter::default());
    if let Some(want) = &case.refused {
        let got = plan.err().map_or_else(String::new, |e| e.0);
        assert!(got.contains(want.as_str()), "{name}: refused with {got}");
        return;
    }
    let plan = plan.expect("plan");
    let cache = root.join("cache");
    if let Some(want) = &case.baseline {
        let gate = &plan.jobs[0].gates[0].gate;
        let mut cx = lane_ctx(&root, &cache, runner);
        cx.facts.today = "2026-11-25".parse().expect("date");
        baseline::write(gate, &cx).expect("baseline");
        let got = fs::read_to_string(baseline::path(&root, &gate.id)).expect("slow list");
        assert_eq!(&got, want, "{name}");
        return;
    }
    let mut cx = lane_ctx(&root, &cache, runner);
    cx.facts.today = today().parse().expect("today");
    cx.config.tests.soak.clone_from(&case.soak);
    match case.trigger {
        RunKind::Integration => cx.host = Host::Ci { warm_cache: false },
        RunKind::PullRequest => {
            cx.host = Host::Ci { warm_cache: false };
            cx.base = Some(sha.clone());
        }
        RunKind::Lane => cx.base = Some(sha.clone()),
    }
    let report = run::run(&plan, &cx, &mut |_, _| {}).expect("run");
    let written = written_by_done(&plan, &root, &report, (&sha, cx.facts.today));
    assert_eq!(written, case.written, "{name}: written entries");
    let gate = &report.jobs[0].gates[0];
    assert_eq!(
        gate.outcome.fails(),
        case.fails,
        "{name}: {:?}",
        gate.outcome
    );
    let calls = fs::read_to_string(root.join("calls")).unwrap_or_default();
    assert_eq!(
        calls.lines().collect::<Vec<_>>(),
        case.calls,
        "{name}: calls"
    );
    let log = fs::read_to_string(root.join(&gate.log)).expect("log");
    for line in &case.log {
        assert!(
            log.contains(line.as_str()),
            "{name}: the log lacks `{line}`:\n{log}"
        );
    }
}
