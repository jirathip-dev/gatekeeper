use super::*;
use crate::run;
use crate::testing::{Dir, gate, lane};
use gatekeeper_model::{Outcome, Shard};

const RUNNER: &str = "n=$(($(cat n 2>/dev/null || echo 0) + 1)); echo $n > n; echo \"$*\" >> args; [ ! -f $n.xml ] || cp $n.xml out.xml; exit $(cat $n.code 2>/dev/null || echo 0)\n";
const GATE: &str =
    "run = \"sh run.sh {only}\"\n[timed]\nrunner = \"nextest\"\njunit = \"out.xml\"\n";

fn junit(cases: &[(&str, &str, &str, &str)]) -> String {
    let each = cases.iter().map(|(class, name, time, body)| {
        format!("<testcase classname=\"{class}\" name=\"{name}\" time=\"{time}\">{body}</testcase>")
    });
    format!("<testsuites>{}</testsuites>", each.collect::<String>())
}

struct Ran {
    outcome: Outcome,
    log: String,
    sighted: Vec<Sighting>,
}

fn ran(dir: &Dir, cx: &RunCtx) -> Ran {
    dir.repo.init("main").expect("init");
    let gate = gate("rust/tests", GATE);
    fs::dir(&cx.out).expect("out");
    let report = run::gate(&gate, (Shard::ONE, None), &[], cx).expect("ran");
    let log = dir.read(&report.log).expect("log");
    Ran {
        outcome: report.outcome,
        log: log
            .lines()
            .filter(|l| !l.starts_with("$ "))
            .fold(String::new(), |t, l| t + l + "\n"),
        sighted: report.flaky,
    }
}

const RED: Outcome = Outcome::Failed(Failure::Exit(1));

fn repo(name: &str, runs: &[String]) -> Dir {
    let dir = Dir::of(
        name,
        &[
            ("run.sh", RUNNER),
            ("demo/Cargo.toml", "[package]\nname = \"demo\"\n"),
            (
                "demo/tests/it.rs",
                "#[test]\nfn adds() {\n}\n#[test]\nfn takes() {\n}\n",
            ),
            ("demo/tests/soak.rs", "#[test]\nfn long() {\n}\n"),
            ("web/soak.test.ts", "test()\n"),
        ],
    );
    for (n, run) in (1..).zip(runs) {
        dir.write(&format!("{n}.xml"), run);
    }
    dir
}

#[test]
fn a_changed_test_runs_twice_more_and_a_flaky_one_fails() {
    let pass = ("demo::it", "adds", "0.1", "");
    let fail = ("demo::it", "adds", "0.1", "<failure/>");
    let other = ("demo::it", "takes", "0.1", "");
    let runs = [junit(&[pass, other]), junit(&[fail]), junit(&[pass])];
    let dir = repo("timed-flaky", &runs);
    let base = dir.commit("base");
    dir.write(
        "demo/tests/it.rs",
        "#[test]\nfn adds() {\n    1;\n}\n#[test]\nfn takes() {\n}\n",
    );
    let mut cx = lane(&dir);
    cx.base = Some(base);
    let ran = ran(&dir, &cx);
    assert_eq!(ran.outcome, RED, "{}", ran.log);
    let want =
        "2 tests · 1 run 3 times · 0 over 2 s listed\nflaky: demo::it adds passed 2 of 3 runs\n";
    assert_eq!(ran.log, want);
    let only = "-E (binary_id(=demo::it) & test(=adds))";
    assert_eq!(
        dir.read("args").expect("args"),
        format!("\n{only}\n{only}\n")
    );
    assert_eq!(ran.sighted, []);
}

#[test]
fn on_the_integration_branch_a_failed_test_that_passes_again_is_a_sighting() {
    let fail = ("demo::it", "adds", "0.1", "<failure/>");
    let pass = ("demo::it", "adds", "0.1", "");
    let runs = [junit(&[fail]), junit(&[pass]), junit(&[pass])];
    let dir = repo("timed-sighting", &runs);
    dir.write("1.code", "100");
    let head = dir.commit("base");
    let mut cx = lane(&dir);
    cx.host = Host::Ci { warm_cache: false };
    cx.facts.today = "2026-07-01".parse().expect("date");
    let ran = ran(&dir, &cx);
    assert!(matches!(ran.outcome, Outcome::Passed { .. }), "{}", ran.log);
    let seen = Sighting {
        test: TestId("demo::it adds".to_owned()),
        sha: head,
        on: cx.facts.today,
        gate: "rust/tests".to_owned().try_into().expect("id"),
        passed_on_rerun: 2,
    };
    assert_eq!(ran.sighted, [seen]);
}

#[test]
fn a_listed_slow_test_is_named_so_and_a_soak_file_may_not_run_here() {
    let slow = ("demo::it", "adds", "3.0", "");
    let new = ("demo::it", "takes", "3.0", "");
    let soak = ("demo::soak", "long", "0.1", "");
    let page = ("web/soak.test.ts", "loads", "0.1", "");
    let dir = repo("timed-soak", &[junit(&[slow, new, soak, page])]);
    dir.write(
        ".gatekeeper/baseline/rust-tests.txt",
        &format!("{SLOW}demo::it adds\n"),
    );
    dir.commit("base");
    let mut cx = lane(&dir);
    cx.config.tests = toml::from_str("soak = [\"**/soak.*\"]").expect("tests");
    let ran = ran(&dir, &cx);
    assert_eq!(ran.outcome, RED);
    let want = [
        "4 tests · 0 run 3 times · 1 over 2 s listed",
        "soak: demo::soak long ran here, but demo/tests/soak.rs is a [tests] soak file: it runs in a nightly gate only",
        "soak: web/soak.test.ts loads ran here, but web/soak.test.ts is a [tests] soak file: it runs in a nightly gate only",
        "warn: over 2 s, listed: demo::it adds 3.0 s",
        "warn: over 2 s, not listed: demo::it takes 3.0 s",
    ];
    assert_eq!(ran.log.lines().collect::<Vec<_>>(), want);
}

#[test]
fn a_failed_line_without_a_failed_test_keeps_its_exit() {
    let dir = repo("timed-exit", &[junit(&[("demo::it", "adds", "0.1", "")])]);
    dir.write("1.code", "101");
    let ran = ran(&dir, &lane(&dir));
    assert_eq!(ran.outcome, Outcome::Failed(Failure::Exit(101)));
}

#[test]
fn a_report_an_earlier_run_left_is_not_read() {
    let dir = repo("timed-stale", &[]);
    dir.write("out.xml", &junit(&[("demo::it", "adds", "0.1", "")]));
    let file = File::options().write(true).open(dir.path().join("out.xml"));
    file.expect("open")
        .set_modified(SystemTime::UNIX_EPOCH)
        .expect("mtime");
    let ran = ran(&dir, &lane(&dir));
    assert_eq!(ran.outcome, RED);
    assert_eq!(ran.log, "out.xml: not written by this run\n");
}

#[test]
fn the_slow_list_takes_the_tests_over_the_budget_that_ran() {
    let each = [
        ("demo::it", "adds", "2.5", ""),
        ("demo::it", "takes", "0.5", ""),
        ("demo::it", "skips", "9.0", "<skipped/>"),
    ];
    let dir = repo("timed-slow", &[junit(&each)]);
    let gate = gate("rust/tests", GATE);
    let timed = gate.timed.as_ref().expect("timed");
    let slow = slow(&gate, timed, &lane(&dir)).expect("slow");
    assert_eq!(slow, BTreeSet::from([format!("{SLOW}demo::it adds")]));
}
