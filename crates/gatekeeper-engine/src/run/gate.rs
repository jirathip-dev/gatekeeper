use super::RunCtx;
use super::line::{Vars, expand, filled};
use crate::baseline::{self, Baseline};
use crate::graph::cargo;
use crate::health::{self, timed::Run};
use crate::programs::Ended;
use crate::select::Picked;
use crate::{Result, fs, kept};
use gatekeeper_model::{Failure, Gate, GateReport, Platform, Shard, Step, judge};
use std::cell::OnceCell;
use std::fmt::Display;
use std::fs::File;
use std::io::Write as _;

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
    let (cx, env, group) = (at.cx, at.cx.gate_env(), at.gate.timed.is_some());
    match step {
        Step::Run { run } => {
            let line = filled(run, at.gate, at.vars, cx);
            let to = (&*cx.root, &env[..], at.files, group);
            let ran = line.and_then(|l| cx.programs.shell(&l, to, log, at.deadline));
            ended(ran, log)
        }
        Step::Tool { tool, args } => {
            let bin = cx.tool(tool);
            let bin = bin.map_err(|e| said(log, e, Failure::MissingTool(tool.clone())))?;
            let args = expand(args, cx);
            let ran = cx.programs.logged(
                (&bin.to_string_lossy(), &args),
                (&cx.root, &env, group),
                log,
                at.deadline,
            );
            ended(ran, log)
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
    ]);
    vars.extend(health::timed::vars(String::new(), cx));
    Ok(vars)
}

pub(crate) fn gate(
    gate: &Gate,
    (shard, picked): (Shard, Option<&Picked>),
    projects: &[String],
    cx: &RunCtx,
) -> Result<GateReport> {
    let path = health::timed::printed(gate, cx);
    let mut log = fs::new_file(&path)?;
    let start = picked.map_or_else(|| cx.programs.now(), |p| p.start);
    let mut listed = Baseline::load(&cx.root, &gate.id)?;
    let vars = vars(picked, shard, projects, cx)?;
    let at = Run {
        gate,
        cx,
        vars: &vars,
        files: picked.map_or(&[][..], |p| &p.files[..]),
        projects,
        deadline: start + gate.budget.limit(),
    };
    let summary = picked.map_or_else(OnceCell::new, |p| OnceCell::from(p.note.clone()));
    let mut covered = None;
    let (told, sighted) = (OnceCell::new(), OnceCell::new());
    let ready = here(gate, cx, &mut log).and_then(|()| health::before(gate, (cx, &vars), &mut log));
    let result = ready.and_then(|cleared| {
        let mut steps = gate.steps.iter();
        let steps = steps.try_for_each(|s| step(s, &at, (&mut log, &mut listed, &summary)));
        health::after(
            (steps, cleared.as_ref()),
            &at,
            (&mut log, &mut listed, &told, &sighted),
        )?;
        stale(gate, &listed, &mut log, projects)?;
        health::coverage(gate, cx, &mut log, (&told, &mut covered))
    });
    let took = cx.programs.now().duration_since(start).into();
    let mut report = GateReport::unrun(gate, judge(result, took, gate.budget, cx.host));
    report.took = took;
    let log = path.strip_prefix(&cx.root).unwrap_or(&path);
    report.log = log.to_string_lossy().into_owned();
    report.kept = kept::collect(gate, &cx.root, &cx.out)?;
    report.projects = projects.to_vec();
    let n = listed.listed().count();
    let listed = (n > 0).then(|| format!("{n} listed"));
    let notes = [summary.into_inner(), told.into_inner(), listed];
    let notes: Vec<String> = notes.into_iter().flatten().collect();
    report.note = (!notes.is_empty()).then(|| notes.join("; "));
    report.coverage = covered;
    report.flaky = sighted.into_inner().unwrap_or_default();
    Ok(report)
}
