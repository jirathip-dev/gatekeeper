use super::*;
use crate::run;
use crate::testing::{Dir, Shell, gate, lane};
use gatekeeper_model::{Outcome, Platform, Shard};
use std::os::unix::fs::symlink;
use std::sync::Arc;
use std::time::Duration;

const RUNNER: &str = "n=$(($(cat n 2>/dev/null || echo 0) + 1)); echo $n > n; echo \"$*\" >> args; echo \" Nextest run ID run-$n. with nextest profile: ci\"; [ ! -f $n.xml ] || cp $n.xml out.xml; exit $(cat $n.code 2>/dev/null || echo 0)\n";
const OLD: &str = "echo 'Nextest run ID old with nextest profile: ci'";
const GATE: &str =
    "run = \"sh run.sh {only}\"\n[timed]\nrunner = \"nextest\"\njunit = \"out.xml\"\n";

fn junit(cases: &[(&str, &str, &str, &str)]) -> String {
    let each = cases.iter().map(|(class, name, time, body)| {
        format!("<testcase classname=\"{class}\" name=\"{name}\" time=\"{time}\">{body}</testcase>")
    });
    format!("<testsuites>{}</testsuites>", each.collect::<String>())
}

fn of(id: &str, junit: &str) -> String {
    junit.replace("<testsuites>", &format!("<testsuites uuid=\"{id}\">"))
}

struct Ran {
    outcome: Outcome,
    log: String,
    sighted: Vec<Sighting>,
}

fn ran(dir: &Dir, cx: &RunCtx) -> Ran {
    ran_as(GATE, dir, cx)
}

fn ran_as(file: &str, dir: &Dir, cx: &RunCtx) -> Ran {
    dir.repo.init("main").expect("init");
    let gate = gate("rust/tests", file);
    fs::dir(&cx.out).expect("out");
    let report = run::gate(&gate, (Shard::ONE, None), &[], cx).expect("ran");
    let log = dir.read(&report.log).expect("log");
    Ran {
        outcome: report.outcome,
        log: log
            .lines()
            .filter(|l| !l.starts_with("$ ") && !l.contains(" run ID "))
            .fold(String::new(), |t, l| t + l + "\n"),
        sighted: report.flaky,
    }
}

fn slowed(dir: &Dir, junit: &str) -> Result<BTreeSet<String>> {
    let gate = gate("rust/tests", &GATE.replace("out.xml", junit));
    slow(&gate, gate.timed.as_ref().expect("timed"), &lane(dir))
}

const ADDS: (&str, &str, &str, &str) = ("demo::it", "adds", "0.1", "");
const FAILS: (&str, &str, &str, &str) = ("demo::it", "adds", "0.1", "<failure/>");
const UNWRITTEN: &str = "out.xml: not written by this run\n";
const OTHERS: &str = "out.xml: written by another run\n";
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
        dir.write(&format!("{n}.xml"), &of(&format!("run-{n}."), run));
    }
    dir
}

#[test]
fn a_changed_test_runs_twice_more_and_a_flaky_one_fails() {
    let other = ("demo::it", "takes", "0.1", "");
    let runs = [junit(&[ADDS, other]), junit(&[FAILS]), junit(&[ADDS])];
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
    let runs = [junit(&[FAILS]), junit(&[ADDS]), junit(&[ADDS])];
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
fn a_rerun_s_unnamed_failure_or_unexplained_exit_fails_the_gate() {
    let after = ("demo::it", "after", "0.1", "<failure/>");
    let unnamed = "1 tests · 1 run 3 times · 0 over 2 s listed\nfailed: demo::it after in pass 2, a rerun that did not name it\nwarn: flaky: demo::it adds passed 2 of 3 runs: a sighting\n";
    let exited = "a rerun exited 7, and its JUnit file has no failed test\n";
    for (second, exit, log) in [(&[ADDS, after][..], 1, unnamed), (&[ADDS], 7, exited)] {
        let dir = repo("timed-unnamed", &[&[FAILS], second, &[ADDS]].map(junit));
        dir.write("2.code", &exit.to_string());
        let mut cx = lane(&dir);
        cx.host = Host::Ci { warm_cache: false };
        let ran = ran(&dir, &cx);
        let red = Outcome::Failed(Failure::Exit(exit));
        assert_eq!((ran.outcome, ran.log.as_str()), (red, log));
    }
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
    let dir = repo("timed-exit", &[junit(&[ADDS])]);
    dir.write("1.code", "101");
    let ran = ran(&dir, &lane(&dir));
    assert_eq!(ran.outcome, Outcome::Failed(Failure::Exit(101)));
}

#[test]
fn a_report_an_earlier_run_or_the_first_of_three_left_is_not_read() {
    let dir = repo("timed-stale", &[]);
    dir.write("out.xml", &junit(&[ADDS]));
    let ran = ran(&dir, &lane(&dir));
    assert_eq!((ran.outcome, ran.log.as_str()), (RED, UNWRITTEN));
    dir.write("out.xml", &junit(&[("demo::it", "adds", "9.0", "")]));
    assert!(slowed(&dir, "out.xml").is_err_and(|e| e.0.contains(UNWRITTEN.trim())));
    dir.write("3.xml", &of("run-3.", &junit(&[FAILS])));
    dir.write("3.code", "100");
    let mut cx = lane(&dir);
    cx.host = Host::Ci { warm_cache: false };
    let again = self::ran(&dir, &cx);
    assert_eq!((again.outcome, again.log), (RED, ran.log));
    assert_eq!(dir.read("n").as_deref(), Some("4\n"));
}

#[test]
fn a_report_outside_the_repo_or_of_a_gate_that_cannot_run_here_is_left() {
    let outside = Dir::of("timed-outside", &[("out.xml", "theirs")]);
    let dir = repo("timed-escape", &[]);
    symlink(outside.path(), dir.path().join("demo/link")).expect("link");
    let (at, mut cx) = (outside.path().display(), lane(&dir));
    dir.write("out.xml", "kept");
    let escapes =
        format!("{at}/out.xml demo/link/out.xml demo/link/new/out.xml . out.xml/ out.xml/.");
    for junit in escapes.split(' ') {
        let ran = ran_as(&GATE.replace("out.xml", junit), &dir, &cx);
        let why = format!("`{junit}`: [timed] junit names no file in the repo\n");
        assert_eq!((ran.outcome, ran.log), (RED, why));
    }
    assert_eq!(outside.read("out.xml").as_deref(), Some("theirs"));
    cx.platform = Platform::Linux;
    ran_as(&format!("platform = \"macos\"\n{GATE}"), &dir, &cx);
    assert_eq!(dir.read("out.xml").as_deref(), Some("kept"));
    assert_eq!(dir.read("args"), None);
}

#[test]
fn a_child_of_a_timed_out_run_writes_no_report_in_the_next_run_s_turn() {
    let dir = repo("timed-timeout", &[junit(&[ADDS])]);
    dir.write("run.sh", "(sleep 0.4; cp 1.xml out.xml) & wait\n");
    let (mut cx, mut shell) = (lane(&dir), Shell::default());
    shell.cap = Some(Duration::from_millis(200));
    cx.programs = Arc::new(shell);
    assert_eq!(ran(&dir, &cx).outcome, Outcome::Failed(Failure::Timeout));
    dir.write("run.sh", ": \"$(sleep 0.5)\"\n");
    let next = ran(&dir, &lane(&dir));
    assert_eq!((next.outcome, next.log.as_str()), (RED, UNWRITTEN));
}

#[test]
fn a_report_reached_by_a_link_or_a_swapped_folder_is_not_read_by_a_run_a_rerun_or_a_baseline() {
    let failed = of("old", &junit(&[FAILS]));
    let outside = Dir::of("timed-linked", &[("old.xml", &failed)]);
    let old = outside.path().display();
    let link = format!("ln -s {old}/old.xml out.xml");
    let rerun = format!("{OLD}; [ -e n ] && {link} || cp {old}/old.xml out.xml; touch n; exit 1");
    let moved = "`made/out.xml`: [timed] junit names no file in the repo";
    let swapped = "made/out.xml: its folder is not the one cleared before the run";
    let linked = "out.xml: not a regular file";
    for (line, junit, why) in [
        (&*format!("ln -s {old} made"), "made/out.xml", moved),
        (&link, "out.xml", linked),
        (&rerun, "out.xml", linked),
        (&format!("{OLD}; ln -s kept made"), "made/out.xml", swapped),
        ("mv kept out", "out/out.xml", &format!("out/{OTHERS}")),
    ] {
        let [gated, listed] = [(); 2].map(|()| repo("timed-link", &[]));
        for dir in [&gated, &listed] {
            dir.write("kept/out.xml", &failed);
            dir.write("run.sh", line);
        }
        let mut cx = lane(&gated);
        cx.host = Host::Ci { warm_cache: false };
        let ran = ran_as(&GATE.replace("out.xml", junit), &gated, &cx);
        assert_eq!((ran.outcome, ran.log.trim()), (RED, why.trim()), "{line}");
        listed.write("n", "");
        assert!(slowed(&listed, junit).is_err_and(|e| e.0.contains(why.trim())));
    }
}

const LEFT: &str = "met() { i=0; until [ -e $1 ]; do i=$((i+1)); [ $i -lt 1000 ] || exit 9; sleep 0.01; done; }
left() { perl -e 'setpgrp; exec @ARGV' sh -c \"touch left; while [ -e run.sh ] && [ ! -e go ]; do sleep 0.01; done
$1; touch made\" & met left; }\n";

#[test]
fn a_report_from_a_process_an_earlier_run_left_in_its_own_group_is_not_read() {
    let line = format!(
        "{LEFT}if [ -e left ]; then touch go; met made; exit 0; fi
{OLD}; cp old.xml out.xml; left \"{OLD}; cp old.xml out.xml\"\n"
    );
    let ci = Host::Ci { warm_cache: false };
    for (body, host, runs) in [("<failure/>", ci, 1), ("", Host::Lane, 2)] {
        let dir = repo("timed-left", &[]);
        dir.write("run.sh", &line);
        dir.write("old.xml", &of("old", &junit(&[("a", "adds", "0.1", body)])));
        let mut cx = lane(&dir);
        cx.host = host;
        let last = (0..runs).map(|_| ran(&dir, &cx)).last().expect("a run");
        assert_eq!((last.outcome, last.log.as_str()), (RED, OTHERS));
    }
}

const VITEST: &str =
    "run = \"sh run.sh {junit} {only}\"\n[timed]\nrunner = \"vitest\"\njunit = \"web/out.xml\"\n";

#[test]
fn a_vitest_report_replaced_by_an_earlier_run_after_its_announcement_is_not_the_one_read() {
    let soak = ("web/soak.test.ts", "loads", "0.1", "");
    let dir = repo("timed-vitest", &[junit(&[ADDS]), junit(&[soak])]);
    let line = format!(
        "{LEFT}cat $([ -e left ] && echo 2 || echo 1).xml > \"$1\"; echo \"JUNIT report written to $1\"
if [ -e left ]; then touch go; met made; else left \"cp 1.xml $1; cp 1.xml web/out.xml\"; fi\n"
    );
    dir.write("run.sh", &line);
    dir.commit("base");
    let mut cx = lane(&dir);
    cx.config.tests = toml::from_str("soak = [\"**/soak.*\"]").expect("tests");
    let first = ran_as(VITEST, &dir, &cx).outcome;
    assert!(matches!(first, Outcome::Passed { .. }), "{first:?}");
    assert_eq!(dir.read("web/out.xml"), dir.read("1.xml"));
    let next = ran_as(VITEST, &dir, &cx);
    assert_eq!((next.outcome, dir.read("made")), (RED, Some(String::new())));
    assert!(next.log.contains("\nsoak: web/soak.test.ts loads ran here"));
    assert_eq!(dir.read("web/out.xml"), dir.read("2.xml"));
}

const WRITES: &str = "cp 1.xml \"$1\"; echo $# > args; echo \"JUNIT report written to $1\"\n";

fn made(out: &Path) -> usize {
    let each = fs::dirs(out).into_iter();
    each.filter(|d| d.to_string_lossy().contains("/timed-"))
        .count()
}

#[test]
fn a_vitest_run_removes_only_its_own_folder_in_a_checkout_named_with_a_space_or_a_quote() {
    let dir = repo("timed it's $HOME \"here\"", &[junit(&[ADDS])]);
    let (cx, shared) = (lane(&dir), "target/gatekeeper/timed");
    dir.write(&format!("{shared}/theirs.xml"), "kept");
    dir.write("run.sh", WRITES);
    for name in ["first", "second"] {
        let gate = VITEST.replace("web/out", &format!("{shared}/{name}"));
        let ran = ran_as(&gate, &dir, &cx);
        assert!(matches!(ran.outcome, Outcome::Passed { .. }), "{}", ran.log);
        assert_eq!(dir.read("args").as_deref(), Some("1\n"));
    }
    dir.write("run.sh", "exit 3\n");
    assert_eq!(ran_as(VITEST, &dir, &cx).log, format!("web/{UNWRITTEN}"));
    let left = ["first", "second", "theirs"].map(|n| dir.read(&format!("{shared}/{n}.xml")));
    let report = dir.read("1.xml");
    assert_eq!(left, [report.clone(), report, Some("kept".to_owned())]);
    assert_eq!(made(&cx.out), 0);
}

#[test]
fn a_vitest_run_s_folder_reached_by_a_link_is_not_made_read_or_removed_outside() {
    let outside = Dir::of("timed-away", &[("gatekeeper/timed/theirs", "kept")]);
    let away = outside.path().display();
    let swap = format!("own=$(dirname \"$1\"); rm -r \"$own\"; ln -s {away} \"$own\"; {WRITES}");
    for (linked, args) in [(true, None), (false, Some("1\n"))] {
        let dir = repo("timed-away-from", &[junit(&[ADDS])]);
        dir.write("run.sh", &swap);
        if linked {
            symlink(outside.path(), dir.path().join("target")).expect("link");
        }
        let (cx, theirs) = (lane(&dir), "gatekeeper/timed/theirs");
        let ran = ran_as(VITEST, &dir, &cx);
        assert_eq!((ran.outcome, dir.read("args").as_deref()), (RED, args));
        assert!(ran.log.ends_with(": a link out of the repo\n"));
        assert_eq!(
            (made(&cx.out), outside.read(theirs)),
            (0, Some("kept".into()))
        );
    }
    assert!(outside.read("junit.xml").is_some());
}

#[test]
fn an_old_report_at_the_configured_path_or_named_only_by_the_line_is_not_read() {
    let echoed = GATE.replace("sh run.sh", "cp old.xml out.xml; : old");
    for (gate, why) in [(VITEST, UNWRITTEN), (&*echoed, OTHERS)] {
        let dir = repo("timed-old", &[]);
        dir.write("old.xml", &of("old", &junit(&[ADDS])));
        let line = "cp old.xml web/out.xml; echo \"JUNIT report written to $1\"\n";
        dir.write("run.sh", line);
        let ran = ran_as(gate, &dir, &lane(&dir));
        assert!(ran.outcome == RED && ran.log.ends_with(why), "{}", ran.log);
    }
}

#[test]
fn a_report_named_as_the_old_lock_file_or_its_folder_s_removal_ends_no_turn() {
    let dir = repo("timed-lock", &[junit(&[ADDS])]);
    let cx = lane(&dir);
    let _held = turn(&cx).expect("a turn");
    let lock = "target/gatekeeper/timed.lock";
    dir.write("run.sh", &RUNNER.replace("out.xml", lock));
    let ran = ran_as(&GATE.replace("out.xml", lock), &dir, &cx);
    assert!(matches!(ran.outcome, Outcome::Passed { .. }), "{}", ran.log);
    fs::remove(&cx.out).expect("removed");
    assert!(fs::unheld(dir.path()).is_none());
}

#[test]
fn the_slow_list_takes_the_tests_over_the_budget_that_ran() {
    let each = [
        ("demo::it", "adds", "2.5", ""),
        ("demo::it", "takes", "0.5", ""),
        ("demo::it", "skips", "9.0", "<skipped/>"),
    ];
    let dir = repo("timed-slow", &[junit(&each)]);
    let slow = slowed(&dir, "out.xml").expect("slow");
    assert_eq!(slow, BTreeSet::from([format!("{SLOW}demo::it adds")]));
}
