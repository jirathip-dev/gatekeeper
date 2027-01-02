use gatekeeper_engine::health::judge::{self, Evidence};
use gatekeeper_engine::health::{junit, rerun, spans};
use gatekeeper_engine::run::{self, RunCtx};
use gatekeeper_engine::selftest::each;
use gatekeeper_engine::{baseline, ci, plan};
use gatekeeper_model::{
    Case, Changed, Date, Ended, Failure, Filter, Flaky, GateReport, Glob, Host, Millis, Outcome,
    Plan, Report, RunKind, Runner, Secs, Sighting, TestId, TestsConfig, artifact,
};
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::SystemTime;

use crate::repo::{Root, git};
use crate::rng;
use crate::shell::{Fake, Shell, TIMEOUT};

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

fn evidence<'a>(
    runs: &'a [Vec<Case>],
    changed: &'a BTreeSet<Changed>,
    kind: RunKind,
) -> Evidence<'a> {
    static UNLISTED: BTreeSet<TestId> = BTreeSet::new();
    static UNSOAKED: BTreeMap<String, String> = BTreeMap::new();
    Evidence {
        runs,
        changed,
        slow: &UNLISTED,
        flaky: &[],
        soak: &UNSOAKED,
        budget: Secs(2),
        kind,
        root: ".",
        today: today().parse().expect("today"),
    }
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
            slow: &slow,
            ..evidence(&runs, &changed, RunKind::PullRequest)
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
    let changed = BTreeSet::new();
    let e = Evidence {
        slow: &slow,
        ..evidence(&runs, &changed, RunKind::Lane)
    };
    assert_eq!(
        judge::verdict(&e).kept,
        BTreeSet::from([TestId("app half".into())])
    );
}

#[test]
fn a_rerun_names_its_files_once_and_past_200_takes_more_calls() {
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
    let only = rerun::only(Runner::Vitest, &again);
    assert_eq!(only, "'src/a.test.ts' 'src/b.test.ts'");
    let sizes = |runner, cases: &[Case]| {
        let again: Vec<&Case> = cases.iter().collect();
        let calls = rerun::calls(runner, &again);
        let ran: BTreeSet<TestId> = calls.iter().flatten().map(|c| c.id()).collect();
        assert_eq!(ran, cases.iter().map(Case::id).collect());
        calls.iter().map(Vec::len).collect::<Vec<_>>()
    };
    assert_eq!(sizes(Runner::Vitest, &[]), [0; 0]);
    let tests =
        |n: usize| -> Vec<Case> { (0..n).map(|i| passed("app", &format!("t{i}"), 1)).collect() };
    assert_eq!(sizes(Runner::Nextest, &tests(rerun::MOST)), [200]);
    assert_eq!(sizes(Runner::Nextest, &tests(450)), [200, 200, 50]);
    assert_eq!(sizes(Runner::Vitest, &tests(450)), [450]);
    let files: Vec<Case> = (0..402)
        .map(|i| passed(&format!("{:03}.test.ts", i % 201), &format!("t{i}"), 1))
        .collect();
    assert_eq!(sizes(Runner::Vitest, &files), [400, 2]);
}

fn vitest_runs(all: &BTreeSet<String>, named: &[String]) -> Vec<String> {
    let excludes = rerun::excludes(named, all, "/r");
    let out = |p: &String| excludes.contains(&format!("--exclude=/r/{p}"));
    let holds = |p: &&String| {
        named
            .iter()
            .any(|n| p.to_lowercase().contains(&n.to_lowercase()))
    };
    all.iter()
        .filter(holds)
        .filter(|p| !out(p))
        .cloned()
        .collect()
}

#[test]
fn a_vitest_rerun_runs_no_file_whose_path_only_holds_a_named_one() {
    let names = (0..200).map(|i| format!("src/{i:03}.test.ts"));
    let mut files: Vec<String> = names.chain(["z/src/000.test.ts".into()]).collect();
    let cases: Vec<Case> = files.iter().map(|f| passed(f, "one", 1)).collect();
    let all = ["Z/src/001.test.ts", "src/002.test.tsx", "src/other.test.ts"];
    let all = files
        .iter()
        .cloned()
        .chain(all.map(str::to_owned))
        .collect();
    let calls = rerun::calls(Runner::Vitest, &cases.iter().collect::<Vec<_>>());
    let ran = calls
        .iter()
        .map(|c| vitest_runs(&all, &rerun::files(c, "")));
    let mut ran = ran.collect::<Vec<_>>().concat();
    ran.sort();
    files.sort();
    assert_eq!((calls.len(), ran), (2, files));
    let all = "p/src/a.ts p/z/src/a.ts z/p/src/a.ts q/src/a.ts p/[+(b)]/src/a.ts !z/p/src/a.ts";
    let all = all.split(' ').map(str::to_owned).collect();
    let want = r"\!z/p/src/a.ts p/\[\+\(b\)\]/src/a.ts p/z/src/a.ts z/p/src/a.ts";
    let want = want.split(' ').collect::<Vec<_>>();
    let want: Vec<_> = (want.iter().map(|p| format!("--exclude=/a+b/{p}"))).collect();
    assert_eq!(rerun::excludes(&["p/src/a.ts".into()], &all, "/a+b"), want);
}

#[test]
fn a_rerun_owes_each_test_of_a_name_a_result_in_each_pass_and_a_skip_is_none() {
    let changed = BTreeSet::from([Changed::TsFile("a.test.ts".into())]);
    let (pull, push) = (RunKind::PullRequest, RunKind::Integration);
    let ended = [Ended::Passed, Ended::Failed, Ended::Skipped];
    let ended: BTreeMap<char, Ended> = "PFs".chars().zip(ended).collect();
    for (kind, runs, want) in [
        (
            push,
            "F s P",
            "no result: ID was skipped in pass 2, a rerun that named it",
        ),
        (
            pull,
            "PP P PP",
            "no result: ID has 1 of its 2 results in pass 2, a rerun that named it",
        ),
        (
            pull,
            "PP PP Ps",
            "no result: ID has 1 of its 2 results in pass 3, a rerun that named it",
        ),
        (pull, "PF PF PF", "failed: ID in all 3 runs"),
        (pull, "PP PF PP", "flaky: ID passed 2 of 3 runs"),
        (pull, "P PF P", "flaky: ID passed 2 of 3 runs"),
        (push, "PF FP PF", "failed: ID in all 3 runs"),
        (push, "PF PP PF", ""),
        (pull, "Ps Ps sP", ""),
    ] {
        let case = |c| Case {
            ended: ended[&c],
            ..passed("a.test.ts", "adds", 1)
        };
        let each: Vec<Vec<Case>> = runs
            .split(' ')
            .map(|r| r.chars().map(case).collect())
            .collect();
        let e = evidence(&each, &changed, kind);
        let found = judge::verdict(&e).findings.join("\n");
        assert_eq!(found, want.replace("ID", "a.test.ts adds"), "{runs}");
        let summary = judge::verdict(&e).summary;
        let count = match runs {
            "F s P" => "1 due 3 runs, 2 of 3 results",
            "PP P PP" | "PP PP Ps" => "2 due 3 runs, 5 of 6 results",
            _ if runs.starts_with("PP") || runs.starts_with("PF") => "2 run 3 times",
            _ => "1 run 3 times",
        };
        assert_eq!(summary.split(" · ").nth(1), Some(count), "{runs}");
    }
}

fn suite(args: &[String], cwd: &Path, _: &BTreeMap<String, String>) -> (i32, String) {
    let after = |flag| args.windows(2).filter(move |w| w[0] == flag).map(|w| &w[1]);
    let sets: Vec<&String> = after("-E").collect();
    let named = |class: &str, name: &str| {
        let (binary, one) = (format!("(={class})"), format!("(={class}) & test(={name})"));
        let holds = |s: &&String| s.contains(&one) || s.ends_with(&binary);
        sets.is_empty() || sets.iter().any(holds)
    };
    let part = after("--partition").next().map_or("1/1", |p| &p[6..]);
    let (index, of) = part.split_once('/').expect("a shard");
    let [index, of] = [index, of].map(|n| n.parse::<usize>().expect("a number"));
    let big = (0..450).map(|i| ("app::big", format!("t{i}")));
    let all = big.chain((0..50).map(|i| ("app::other", format!("t{i}"))));
    let named = all.filter(|(c, n)| named(c, n));
    let ran: Vec<(&str, String)> = named.skip(index - 1).step_by(of).collect();
    let calls = fs::read_to_string(cwd.join("calls")).unwrap_or_default();
    let ids: Vec<String> = ran.iter().map(|(c, n)| format!("{c}/{n}")).collect();
    let calls = calls + &ids.join(" ") + "\n";
    fs::write(cwd.join("calls"), &calls).expect("calls");
    let told = |file: &str| fs::read_to_string(cwd.join(file)).unwrap_or_default();
    if told("killed") == calls.lines().count().to_string() {
        return (TIMEOUT, String::new());
    }
    let (failed, lost) = (told("failed"), told("lost"));
    let lost = |id: &String| calls.lines().count() == 3 && *id == lost;
    let after = calls.lines().count() > 1 && failed == "app::big/after";
    let after = after.then(|| (("app::big", "after".to_owned()), failed.clone()));
    let kept = ran.into_iter().zip(ids).filter(|(_, id)| !lost(id));
    let kept = kept.chain(after);
    let each = kept.map(|((class, name), id)| {
        let body = "<failure/>".repeat(failed.split(' ').filter(|f| *f == id).count());
        format!("<testcase classname=\"{class}\" name=\"{name}\" time=\"0.1\">{body}</testcase>")
    });
    let (id, each) = (calls.lines().count().to_string(), each.collect::<String>());
    let junit = format!("<testsuites uuid=\"{id}\">{each}</testsuites>");
    fs::write(cwd.join("junit.xml"), junit).expect("junit");
    (0, announced(&id))
}

const SUITE: &str = "run = \"sh suite.sh {only}\"\n";
const SHARDED: &str = "shards = 2\nrun = \"sh suite.sh --partition count:{shard} -E 'binary_id(=app::big)' {only}\"\n";

fn past_200(name: &str, run: &str, told: &[(&str, &str)]) -> (Root, GateReport) {
    let case = fs::read_to_string(dir().join("_past-200.toml")).expect("case");
    let mut case: Run = toml::from_str(&case).expect("a case");
    case.gate = case.gate.replace(SUITE, run);
    let told = told.iter().map(|&(f, text)| (f.into(), text.into()));
    case.head.extend(told);
    let (root, sha) = repo(name, &case);
    let mut plan = planned(&root).expect("plan");
    plan.jobs.truncate(1);
    let mut cx = lane_ctx(&root, &root.join("cache"), suite);
    cx.base = Some(sha);
    let mut report = run::run(&plan, &cx, &mut |_, _| {}).expect("run");
    (root, report.jobs[0].gates.remove(0))
}

fn reruns_only_the_touched(name: &str, run: &str, sizes: &[usize]) -> GateReport {
    let (root, gate) = past_200(name, run, &[]);
    assert!(!gate.outcome.fails(), "{:?}", gate.outcome);
    let calls = fs::read_to_string(root.join("calls")).expect("calls");
    let calls: Vec<Vec<&str>> = calls.lines().map(|l| l.split(' ').collect()).collect();
    assert_eq!(calls.iter().map(Vec::len).collect::<Vec<_>>(), sizes);
    let touched = calls[0].iter().filter(|id| id.starts_with("app::big/"));
    let touched: Vec<&str> = touched.copied().collect();
    for pass in calls[1..].chunks(sizes.len() / 2) {
        assert_eq!(pass.concat(), touched);
    }
    gate
}

#[test]
fn bug_480_past_200_touched_tests_a_rerun_runs_exactly_those() {
    let sizes = [500, 200, 200, 50, 200, 200, 50];
    let gate = reruns_only_the_touched("past-200", SUITE, &sizes);
    let note = "500 tests · 450 run 3 times · 0 over 2 s listed";
    assert_eq!(gate.note.as_deref(), Some(note));
}

#[test]
fn a_rerun_of_a_shard_with_its_own_filterset_runs_exactly_its_touched_tests() {
    reruns_only_the_touched("past-200-shard", SHARDED, &[225, 200, 25, 200, 25]);
}

#[test]
fn a_named_test_without_a_result_in_a_rerun_fails_the_gate() {
    let (root, gate) = past_200("past-200-lost", SUITE, &[("lost", "app::big/t201")]);
    assert_eq!(gate.outcome, Outcome::Failed(Failure::Exit(1)));
    let log = fs::read_to_string(root.join(&gate.log)).expect("log");
    let want = "no result: app::big t201 is not in the JUnit file of pass 2, a rerun that named it";
    assert_eq!(log.lines().last(), Some(want));
}

#[test]
fn a_rerun_line_loses_the_filtersets_of_the_command_that_takes_only() {
    let same = [
        "cargo nextest run --profile ci {only}",
        "grep -E 'a' b && cargo nextest run {only} | grep -E c",
        "sudo -E cargo nextest run {only} -- -E",
        "(cargo nextest list -E 'a'); cargo nextest run {only}",
        "sudo -E cargo 'nextest' run -v '-p' E -PE -FE --exclude E {only} '--' -vE",
    ];
    let cut = [
        ("n run -E 'a | b; c' {only}", "n run   {only}"),
        ("n {only} 2>&1 -E a\\ b -p c", "n {only} 2>&1   -p c"),
        (r#"n --filterset "a \" {" --lib {only}"#, "n   --lib {only}"),
        ("n --filterset='a b' -E'c d' {only}", "n   {only}"),
        ("n -E $(cat (a) b) \\\n {only}", "n   \\\n {only}"),
        ("n --filter-expr\\\n a {only}", "n   {only}"),
        ("n -vE 'test(=b)' -rvE'c' {only}", "n -v  -rv {only}"),
        ("# Don't\nn -E a {only}", "# Don't\nn   {only}"),
        (
            "b;# \"\\\nn $(a # ')\n) -E a {only} # -E '",
            "b;# \"\\\nn $(a # ')\n)   {only} # -E '",
        ),
        (
            "n a#' ' ''#\" \" \\ # -E a {only}",
            "n a#' ' ''#\" \" \\ #   {only}",
        ),
        (
            "n '-E' 'test(=b)' \"-vE\" b -\\E=c {only}",
            "n   -v   {only}",
        ),
        (
            "'nextest' run '--filterset' b --\"filter-expr=b\" {only}",
            "'nextest' run    {only}",
        ),
    ];
    for (line, want) in same.map(|line| (line, line)).into_iter().chain(cut) {
        assert_eq!(rerun::narrowed(Runner::Nextest, line), want);
        assert_eq!(rerun::narrowed(Runner::Vitest, line), line);
    }
}

#[test]
fn a_limit_hit_in_a_rerun_names_the_pass_and_what_had_failed() {
    for (call, failed, want) in [
        ("1", "", None),
        ("2", "", Some((2, "no test"))),
        ("3", "app::big/t0", Some((2, "1 test"))),
        ("3", "app::big/after", Some((2, "1 test"))),
        ("5", "app::big/t0 app::big/t449", Some((3, "2 tests"))),
        ("7", "", Some((3, "no test"))),
    ] {
        let name = format!("killed-{call}-{}", failed.len());
        let (root, gate) = past_200(&name, SUITE, &[("killed", call), ("failed", failed)]);
        assert_eq!(gate.outcome, Outcome::Failed(Failure::Timeout), "{name}");
        let last = want.map_or("killed: over five times the budget".to_owned(), |(pass, had)| format!("killed in pass {pass} of 3, a rerun of 450 of the tests: {had} had failed in the calls that finished"));
        assert_eq!(gate.note.as_ref(), want.map(|_| &last), "{name}");
        let log = fs::read_to_string(root.join(&gate.log)).expect("log");
        assert_eq!(log.lines().last(), Some(&*last), "{name}");
    }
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
        let config = toml::from_str("test = [\"gpu/*\"]").expect("tests");
        spans::changed(&touched, &texts, &BTreeMap::new(), &config)
    };
    assert_eq!(
        at("src/a.test.ts"),
        BTreeSet::from([Changed::TsFile("src/a.test.ts".into())])
    );
    assert_eq!(at("src/a.ts"), BTreeSet::new());
    assert_eq!(at("Tests/AppTests/ATests.swift"), BTreeSet::new());
    assert_eq!(at("gpu/a.wgsl"), BTreeSet::new());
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
            soak: &soak,
            root: "web",
            ..evidence(&runs, &changed, RunKind::Lane)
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
        fakes: vec![("runner.sh", runner), ("suite.sh", suite)],
        ..Shell::default()
    });
    cx
}

fn planned(root: &Root) -> gatekeeper_engine::Result<Plan> {
    let config = toml::from_str("packs = []\nintegration = \"staging\"\npin = \"checkout\"\n");
    let config = config.expect("config");
    plan::repo(&config, root, &|_| Host::Lane, &Filter::default())
}

fn timed_case(name: &str, case: &Run, runner: Fake) {
    let (root, sha) = repo(name, case);
    let plan = planned(&root);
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
