use super::*;
use crate::testing::{Dir, gate as gate_of, lane};
use gatekeeper_model::{ProofStatus, Shard, Trigger, Workspace};

mod steps;

fn job(leg: &str, after: Option<&str>, gates: Vec<(Gate, Decision)>) -> Job {
    let gates = gates.into_iter().map(|(gate, decision)| Planned {
        gate,
        decision,
        projects: Vec::new(),
    });
    Job {
        leg: leg.to_owned(),
        shard: Shard::ONE,
        after: after.map(str::to_owned),
        platform: platform(),
        setup: [].into(),
        gates: gates.collect(),
    }
}

fn plan(jobs: Vec<Job>) -> Plan {
    Plan {
        affected: None,
        workspace: Workspace::default(),
        trigger: Trigger::default(),
        jobs,
    }
}

fn ran(jobs: Vec<Job>, cx: &RunCtx) -> Report {
    let mut seen = Vec::new();
    let mut see = |gate: &Gate, done: &GateReport| {
        assert_eq!(gate.id, done.id);
        seen.push(done.id.to_string());
    };
    let report = run(&plan(jobs), cx, &mut see).expect("ran");
    let gates = report.jobs.iter().flat_map(|j| &j.gates);
    assert_eq!(seen, gates.map(|g| g.id.to_string()).collect::<Vec<_>>());
    report
}

fn told(report: &Report) -> Vec<(&str, String)> {
    let each = report
        .jobs
        .iter()
        .flat_map(|j| j.gates.iter().map(move |g| (j, g)));
    each.map(|(j, g)| (j.leg.as_str(), format!("{:?}", g.outcome)))
        .collect()
}

const PASSED: &str = "Passed { slow: false }";
const WAITED: &str = "Skipped(AfterFailed)";

#[test]
fn a_leg_after_another_runs_only_when_that_one_passed() {
    let dir = Dir::of("run-after", &[]);
    let cx = lane(&dir);
    let gate = |id: &str, line: &str| (gate_of(id, &format!("run = \"{line}\"\n")), Decision::Run);
    let legs = |line: &str| {
        vec![
            job(
                "a",
                None,
                vec![gate("local/a", "exit 0"), gate("local/b", line)],
            ),
            job("b", Some("a"), vec![gate("local/c", "exit 0")]),
            job("c", Some("none"), vec![gate("local/d", "exit 0")]),
        ]
    };
    let good = ran(legs("exit 0"), &cx);
    let all = [("a", PASSED), ("a", PASSED), ("b", PASSED), ("c", PASSED)];
    assert_eq!(told(&good), all.map(|(l, o)| (l, o.to_owned())));
    let bad = ran(legs("exit 1"), &cx);
    let red = "Failed(Exit(1))";
    let some = [("a", PASSED), ("a", red), ("b", WAITED), ("c", PASSED)];
    assert_eq!(told(&bad), some.map(|(l, o)| (l, o.to_owned())));
}

#[test]
fn a_gate_not_run_says_why_and_the_report_is_kept() {
    let dir = Dir::of("run-unrun", &[]);
    let cx = lane(&dir);
    let gate = || gate_of("local/a", "run = \"exit 1\"\n");
    let off = Decision::Off("slow".to_owned());
    let gates = vec![(gate(), off), (gate(), Decision::Skip(Skip::Nightly))];
    let report = ran(vec![job("a", None, gates)], &cx);
    let want = ["Off(\"slow\")", "Skipped(Nightly)"];
    assert_eq!(told(&report), want.map(|o| ("a", o.to_owned())));
    assert!(report.proofs.is_none());
    let kept = dir.read("target/gatekeeper/report.json").expect("kept");
    let kept: Report = serde_json::from_str(&kept).expect("report");
    assert_eq!(
        (told(&kept), kept.version.as_str()),
        (told(&report), VERSION)
    );
}

#[test]
fn only_the_first_job_s_setup_is_the_time_since_the_job_started() {
    let dir = Dir::of("run-setup", &[]);
    let mut cx = lane(&dir);
    let setups = |cx: &RunCtx| -> Vec<u64> {
        let report = ran(vec![job("a", None, vec![]), job("b", None, vec![])], cx);
        report.jobs.iter().map(|j| j.setup.0).collect()
    };
    assert_eq!(setups(&cx), [0, 0]);
    cx.job_start = Some(SystemTime::UNIX_EPOCH);
    let told = setups(&cx);
    assert!(told[0] >= 60_000 && told[1] == 0, "{told:?}");
}

#[test]
fn a_law_s_run_is_proof_at_a_clean_commit() {
    let dir = Dir::of("run-proof", &[(".gitignore", "target\n")]);
    let head = dir.commit("one");
    let law = "run = \"exit 0\"\n[law]\nholds = [\"a\"]\n";
    let gates = vec![(gate_of("local/a", law), Decision::Run)];
    let report = ran(vec![job("a", None, gates)], &lane(&dir));
    assert_eq!(report.proofs.and_then(|p| p.head), Some(head));
    let status = report.jobs[0].gates[0].proof.as_ref().map(|p| p.status);
    assert_eq!(status, Some(ProofStatus::Passed));
}

#[test]
fn overlapping_timed_gates_each_read_and_show_their_own_run_and_count_no_wait() {
    let dir = Dir::of("run-overlap", &[]);
    dir.repo.init("main").expect("init");
    let check = |who: &str, id: &str, at: &str| {
        let case = format!("<testcase classname=\"{who}\" name=\"adds\" time=\"9\"/>");
        let case = format!("<testsuites uuid=\"{who}\">{case}</testsuites>");
        dir.write(&format!("{who}.xml"), &case);
        let timed = format!("[timed]\nrunner = \"nextest\"\njunit = \"{at}\"\n");
        let gate = gate_of(id, &format!("run = \"sh run.sh {{only}}\"\n{timed}"));
        let plan = plan(vec![job("any", None, vec![(gate, Decision::Run)])]);
        let mut cx = lane(&dir);
        cx.env = vec![("WHO".into(), who.into()), ("AT".into(), at.into())];
        let shown = run(&plan, &cx, &mut |_, done| {
            let own = format!(
                "$ sh -c sh run.sh  sh\nNextest run ID {who} with nextest profile: ci\n1 tests · 0 run 3 times · 0 over 2 s listed\nwarn: over 2 s, not listed: {who} adds 9.0 s\n"
            );
            assert_eq!(dir.read(&done.log), Some(own));
            assert!(done.took.0 < 20_000, "{who} counts its wait");
            assert!(fs::unheld(dir.path()).is_none(), "{who} has no turn");
        });
        shown.expect("ran");
    };
    for (first, last) in [("sleep 10", ""), ("true", "$(sleep 0.1)")] {
        let ran = format!("Nextest run ID $WHO{last} with nextest profile: ci");
        dir.write(
            "run.sh",
            &format!("{first}; cp $WHO.xml $AT; echo \"{ran}\"\n"),
        );
        std::thread::scope(|s| {
            s.spawn(|| check("a", "rust/tests", "out.xml"));
            s.spawn(|| check("b", "rust/tests", "out.xml"));
            s.spawn(|| check("c", "local/other", "OUT.xml"));
        });
    }
}

const SELECT: &str = "run = \"echo {files} {only} > {report}; [ ! -f ran ] || [ ! -f slow ] || sleep 999; touch ran; cat 1.xml > {junit}; echo JUNIT report written to {junit}\"
[select]\nvitest = \"v\"\nfull = []\n[timed]\nrunner = \"vitest\"\njunit = \"out.xml\"\n";
const SELECTED: &str = "universe = 9\nselected = 2\nslice = 2\ndigest = \"\"\ntook = 0\n[by]\n";

#[test]
fn a_selected_gate_keeps_its_note_and_its_first_report_through_the_reruns() {
    let files = ["web/a.test.ts", "web/b.test.ts"];
    let first = files.map(|f| format!("<testcase classname=\"{f}\" name=\"adds\" time=\"0.1\"/>"));
    let first = format!("<testsuites>{}</testsuites>", first.concat());
    let done = "2 tests · 1 run 3 times · 0 over 2 s listed";
    let killed = "killed in pass 2 of 3, a rerun of 1 of the tests: no test had failed in the calls that finished";
    for (speed, want) in [("fast", done), ("slow", killed)] {
        let dir = Dir::of("run-select", &[("1.xml", &first), (files[0], "")]);
        dir.write("z/web/A.test.ts", "");
        let mut cx = lane(&dir);
        cx.base = Some(dir.commit("base"));
        dir.write(files[0], "test()\n");
        dir.write(speed, "");
        fs::dir(&cx.out).expect("out");
        let picked = select::Picked {
            files: files.map(str::to_owned).to_vec(),
            digest: String::new(),
            note: "selected 2 of 9".to_owned(),
            start: cx.programs.now(),
            report: cx.out.join("unit.json"),
            selected: toml::from_str(SELECTED).expect("selected"),
        };
        let gate = gate_of("local/unit", SELECT);
        let done = gate::gate(&gate, (Shard::ONE, Some(&picked)), &[], &cx).expect("ran");
        let timeout = Outcome::Failed(gatekeeper_model::Failure::Timeout);
        assert_eq!(done.outcome == timeout, speed == "slow");
        assert_eq!(done.note, Some(format!("selected 2 of 9; {want}")));
        let timed = fs::read(&picked.report).expect("report");
        assert_eq!(timed, "web/a.test.ts web/b.test.ts\n");
        let root = dir.path().canonicalize().expect("root");
        let only = format!("web/a.test.ts --exclude={}/z/web/A.test.ts", root.display());
        let again = fs::read(&cx.out.join("unit.json.rerun")).expect("rerun");
        assert_eq!(again, format!("{only} {only}\n"));
    }
}
