use super::RunCtx;
use super::line::{Vars, expand, filled};
use crate::baseline::{self, Baseline};
use crate::graph::cargo;
use crate::health::{self, timed::Run};
use crate::runner::{self, Ended};
use crate::select::Picked;
use crate::{Error, Result, fetch, kept};
use gatekeeper_model::{Failure, Gate, GateReport, Platform, Shard, Step, judge};
use std::cell::OnceCell;
use std::fmt::Display;
use std::fs::File;
use std::io::Write as _;
use std::time::{Duration, Instant};

type Done = std::result::Result<(), Failure>;

pub(crate) fn said(log: &mut File, line: impl Display, failure: Failure) -> Failure {
    writeln!(log, "{line}").ok();
    failure
}

fn ended(r: Result<Ended>, log: &mut File) -> Done {
    match r {
        Ok(Ended::Exit(0)) => Ok(()),
        Ok(Ended::Exit(code)) => Err(Failure::Exit(code)),
        Ok(Ended::Timeout) => Err(Failure::Timeout),
        Err(e) => Err(said(log, e, Failure::Exit(127))),
    }
}

fn step(
    step: &Step,
    at: &Run,
    (log, listed, note): (&mut File, &mut Baseline, &OnceCell<String>),
) -> Done {
    let (cx, env) = (at.cx, at.cx.gate_env());
    match step {
        Step::Run { run } => {
            let line = filled(run, at.gate, at.vars, cx);
            let to = (&*cx.root, &env[..], at.files);
            ended(
                line.and_then(|l| runner::shell(&l, to, log, at.deadline)),
                log,
            )
        }
        Step::Tool { tool, args } => {
            let bin = fetch::resolve(tool, &cx.cache, &cx.tools);
            let bin = bin.map_err(|e| said(log, e, Failure::MissingTool(tool.clone())))?;
            let args = expand(args, cx);
            ended(
                runner::logged((&bin, &env), &args, &cx.root, log, at.deadline),
                log,
            )
        }
        Step::Check { check } => {
            writeln!(log, "$ check {check}").ok();
            let scratch = cx.out.join("check").join(check);
            let found = baseline::findings(check, &cx.check(&scratch, note, at.projects));
            let findings = listed.unlisted(found);
            for line in note.get().into_iter().chain(&findings) {
                writeln!(log, "{line}").ok();
            }
            held(findings.is_empty())
        }
    }
}

pub(crate) fn killed_after(gate: &Gate) -> Duration {
    Duration::from_secs(u64::from(gate.budget.0).max(1) * 5)
}

pub(crate) fn held(holds: bool) -> Done {
    holds.then_some(()).ok_or(Failure::Exit(1))
}

fn here(gate: &Gate, cx: &RunCtx, log: &mut File) -> Done {
    if gate.platform != Platform::Macos || cx.platform == Platform::Macos {
        return Ok(());
    }
    let (id, runner) = (&gate.id, cx.platform.runner());
    let why = format!(
        "needs macos: {id} runs on a macOS host, this one is {runner}; queue it to a macOS host"
    );
    Err(said(log, why, Failure::CannotRunHere(Platform::Macos)))
}

fn stale(gate: &Gate, listed: &Baseline, log: &mut File, projects: &[String]) -> Done {
    let lower = format!("./.gatekeeper/run baseline {}", gate.id);
    let stale: Vec<&String> = listed.stale(projects).collect();
    for line in &stale {
        writeln!(log, "stale: shrink the baseline ({lower}): {line}").ok();
    }
    held(stale.is_empty())
}

fn vars(picked: Option<&Picked>, shard: Shard, projects: &[String], cx: &RunCtx) -> Result<Vars> {
    let mut vars = picked.map_or_else(Vars::new, Picked::vars);
    let packages = cargo::package_args(&cx.root, projects)?.join(" ");
    vars.extend([
        ("{shard}", shard.to_string()),
        ("{projects}", projects.join(" ")),
        ("{cargo-packages}", packages),
        ("{only}", String::new()),
    ]);
    Ok(vars)
}

pub(crate) fn gate(
    gate: &Gate,
    (shard, picked): (Shard, Option<&Picked>),
    projects: &[String],
    cx: &RunCtx,
) -> Result<GateReport> {
    let path = cx.out.join(format!("{}.log", gate.id.file_stem()));
    let mut log = File::create(&path).map_err(|e| Error::at(&path, e))?;
    let start = picked.map_or_else(Instant::now, |p| p.start);
    let mut listed = Baseline::load(&cx.root, &gate.id)?;
    let vars = vars(picked, shard, projects, cx)?;
    let at = Run {
        gate,
        cx,
        vars: &vars,
        files: picked.map_or(&[][..], |p| &p.files[..]),
        projects,
        start,
        deadline: start + killed_after(gate),
    };
    let summary = picked.map_or_else(OnceCell::new, |p| OnceCell::from(p.note.clone()));
    let mut covered = None;
    let steps = here(gate, cx, &mut log).and_then(|()| {
        let mut steps = gate.steps.iter();
        steps.try_for_each(|s| step(s, &at, (&mut log, &mut listed, &summary)))
    });
    let sighted = OnceCell::new();
    let out = (&mut log, &mut listed, &summary, &sighted);
    let result = health::after(steps, &at, out)
        .and_then(|()| stale(gate, &listed, &mut log, projects))
        .and_then(|()| health::coverage(gate, cx, &mut log, (&summary, &mut covered)));
    let took = start.elapsed().into();
    let mut report = GateReport::unrun(gate, judge(result, took, gate.budget, cx.host));
    report.took = took;
    let log = path.strip_prefix(&cx.root).unwrap_or(&path);
    report.log = log.to_string_lossy().into_owned();
    report.kept = kept::collect(gate, &cx.root, &cx.out)?;
    report.projects = projects.to_vec();
    let n = listed.listed().count();
    let listed = (n > 0).then(|| format!("{n} listed"));
    let notes: Vec<String> = summary.into_inner().into_iter().chain(listed).collect();
    report.note = (!notes.is_empty()).then(|| notes.join("; "));
    report.coverage = covered;
    report.flaky = sighted.into_inner().unwrap_or_default();
    Ok(report)
}
