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

fn ran(jobs: Vec<Job>, cx: &RunCtx) -> Report {
    let plan = Plan {
        affected: None,
        workspace: Workspace::default(),
        trigger: Trigger::default(),
        jobs,
    };
    let mut seen = Vec::new();
    let mut see = |gate: &Gate, done: &GateReport| {
        assert_eq!(gate.id, done.id);
        seen.push(done.id.to_string());
    };
    let report = run(&plan, cx, &mut see).expect("ran");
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
