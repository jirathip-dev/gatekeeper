use crate::select;
use crate::{Result, VERSION, cache, fs, health, kept};
use gatekeeper_model::{
    Decision, Gate, GateReport, Job, JobReport, Millis, Outcome, Plan, Planned, Report, Skip,
};
use std::time::SystemTime;

mod cx;
mod evidence;
mod gate;
mod line;

pub use cx::{CheckCx, RunCtx, out_dir, platform};
pub(crate) use gate::{gate, held, said};
pub use line::script;
pub(crate) use line::{Vars, filled};

fn after_passed(job: &Job, done: &[JobReport], cx: &RunCtx) -> Result<bool> {
    let Some(after) = &job.after else {
        return Ok(true);
    };
    let mut first = done.iter().filter(|j| j.leg == *after).peekable();
    if first.peek().is_some() {
        return Ok(first.flat_map(|j| &j.gates).all(|g| !g.outcome.fails()));
    }
    match &cx.after_reports {
        Some(dir) => kept::receive(dir, after, &cx.root),
        None => Ok(true),
    }
}

fn one(planned: &Planned, plan: &Plan, job: &Job, cx: &RunCtx) -> Result<GateReport> {
    let picked = match select::pick(planned, (plan, job.shard), cx) {
        Ok(picked) => picked,
        Err(ended) => return Ok(*ended),
    };
    let run = |projects: &[String]| gate(&planned.gate, (job.shard, picked.as_ref()), projects, cx);
    let report = match &cx.results {
        Some(results) => {
            let files = picked.as_ref().map(|p| p.digest.as_str());
            let at = (job.shard, &plan.workspace, files);
            cache::gate(results, planned, at, (&cx.root, &*cx.programs), run)?
        }
        None => run(&planned.projects)?,
    };
    select::reported(picked.as_ref(), report, &cx.root)
}

/// # Errors
pub fn run(plan: &Plan, cx: &RunCtx, seen: &mut dyn FnMut(&Gate, &GateReport)) -> Result<Report> {
    fs::dir(&cx.out)?;
    let mut report = Report {
        version: VERSION.into(),
        affected: plan.affected.clone(),
        proofs: evidence::start(plan, &*cx.repo),
        jobs: Vec::new(),
    };
    for (i, job) in plan.jobs.iter().enumerate() {
        let start = cx.job_start.filter(|_| i == 0);
        let setup = start.map(|t| SystemTime::now().duration_since(t).unwrap_or_default());
        let setup = setup.map_or(Millis(0), Into::into);
        let waited = after_passed(job, &report.jobs, cx)?;
        let mut gates = Vec::new();
        for planned in &job.gates {
            let runs = waited && matches!(planned.decision, Decision::Run);
            let turn = runs.then(|| health::turn(&planned.gate, cx)).transpose()?;
            let unrun = |outcome| GateReport::unrun(&planned.gate, outcome);
            let mut done = match &planned.decision {
                Decision::Run if !waited => unrun(Outcome::Skipped(Skip::AfterFailed)),
                Decision::Run => one(planned, plan, job, cx)?,
                Decision::Skip(skip) => unrun(Outcome::Skipped(*skip)),
                Decision::Off(why) => unrun(Outcome::Off(why.clone())),
            };
            done.proof = evidence::observe(&planned.gate, &done, &cx.root);
            seen(&planned.gate, &done);
            drop(turn);
            gates.push(done);
        }
        report.jobs.push(JobReport {
            leg: job.leg.clone(),
            shard: job.shard,
            host: cx.host,
            setup,
            gates,
        });
    }
    evidence::finish(report.proofs.as_mut(), &*cx.repo);
    fs::write_json(&cx.out.join("report.json"), &report)?;
    Ok(report)
}

#[cfg(test)]
mod tests;
