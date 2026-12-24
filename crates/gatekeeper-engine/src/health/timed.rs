use super::judge::{self, Evidence, SLOW};
use super::{flaky, junit, rerun, spans};
use crate::arch::any;
use crate::baseline::Baseline;
use crate::graph::cargo;
use crate::run::{RunCtx, Vars, filled, held, said};
use crate::runner::{self, Ended as Exit};
use crate::{Error, Result, fs};
use gatekeeper_model::{
    Case, Changed, Ended, Failure, Gate, Host, RunKind, Sighting, Step, TestId, Timed,
};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Display;
use std::fs::File;
use std::io::Write as _;
use std::path::Path;
use std::time::{Instant, SystemTime};

pub(crate) struct Run<'a> {
    pub gate: &'a Gate,
    pub cx: &'a RunCtx,
    pub vars: &'a Vars,
    pub files: &'a [String],
    pub projects: &'a [String],
    pub start: Instant,
    pub deadline: Instant,
}

fn fresh(cx: &RunCtx, timed: &Timed, since: SystemTime) -> Result<Vec<Case>> {
    let path = cx.root.join(&timed.junit);
    let bad = |e: &dyn Display| Error(format!("{}: {e}", timed.junit));
    match path.metadata().and_then(|m| m.modified()) {
        Ok(at) if at >= since => {}
        Ok(_) => return Err(bad(&"not written by this run")),
        Err(e) => return Err(bad(&format!("no JUnit file: {e}"))),
    }
    junit::read(&fs::read(&path)?).map_err(|e| bad(&e))
}

fn kind(cx: &RunCtx) -> RunKind {
    match (cx.host, &cx.base) {
        (Host::Lane, _) => RunKind::Lane,
        (_, Some(_)) => RunKind::PullRequest,
        (_, None) => RunKind::Integration,
    }
}

fn package(root: &Path, path: &str) -> Option<(String, String)> {
    let dirs = Path::new(path).ancestors().skip(1);
    let mut named = dirs.filter_map(|d| {
        let table = fs::toml(&root.join(d).join("Cargo.toml")).ok()?;
        Some((
            d.to_string_lossy().into_owned(),
            cargo::name(&table)?.to_owned(),
        ))
    });
    named.next().filter(|_| fs::has_ext(Path::new(path), "rs"))
}

fn changed(cx: &RunCtx) -> Result<BTreeSet<Changed>> {
    let Some(base) = &cx.base else {
        return Ok(BTreeSet::new());
    };
    let args = ["diff", "-U0", "-M", "--no-ext-diff", "--no-color", base];
    let touched = spans::hunks(&runner::git(&cx.root, &args)?);
    let (mut texts, mut krates) = (BTreeMap::new(), BTreeMap::new());
    for path in touched.keys() {
        if let Ok(text) = fs::read(&cx.root.join(path)) {
            texts.insert(path.clone(), text);
        }
        krates.extend(package(&cx.root, path));
    }
    Ok(spans::changed(&touched, &texts, &krates, &cx.config.tests))
}

fn soak(cx: &RunCtx, log: &mut File) -> BTreeMap<String, String> {
    let mut files = runner::listed(&cx.root, &[]).unwrap_or_else(|e| {
        writeln!(log, "soak files: {e}").ok();
        Vec::new()
    });
    files.retain(|p| any(&cx.config.tests.soak, p));
    let keyed = files.into_iter().filter_map(|path| {
        let key = if fs::has_ext(Path::new(&path), "rs") {
            let krates = package(&cx.root, &path).into_iter().collect();
            spans::binary(&path, &krates)?
        } else {
            path.clone()
        };
        Some((key, path))
    });
    keyed.collect()
}

fn again(
    timed: &Timed,
    tests: &[&Case],
    at: &Run,
    log: &mut File,
) -> std::result::Result<Vec<Case>, Failure> {
    let Some(Step::Run { run }) = at.gate.steps.first() else {
        return Err(Failure::Exit(1));
    };
    let mut vars = at.vars.clone();
    vars.retain(|(k, _)| *k != "{only}");
    vars.push(("{only}", rerun::only(timed.runner, tests)));
    let files = match at.gate.select {
        Some(_) => rerun::files(tests, &timed.root),
        None => Vec::new(),
    };
    let since = SystemTime::now();
    let ran = filled(run, at.gate, &vars, at.cx).and_then(|line| {
        let env = at.cx.gate_env();
        runner::shell(&line, (&at.cx.root, &env, &files), log, at.deadline)
    });
    let cases = match ran {
        Ok(Exit::Timeout) => return Err(Failure::Timeout),
        ran => ran.and_then(|_| fresh(at.cx, timed, since)),
    };
    cases.map_err(|e| said(log, e, Failure::Exit(1)))
}

fn listed(listed: &Baseline) -> BTreeSet<TestId> {
    let slow = listed.listed().filter_map(|l| l.strip_prefix(SLOW));
    slow.map(|t| TestId(t.to_owned())).collect()
}

fn sightings(seen: Vec<(TestId, u8)>, at: &Run) -> Vec<Sighting> {
    let head = at.cx.facts.head.clone();
    let sha = head.or_else(|| runner::git(&at.cx.root, &["rev-parse", "HEAD"]).ok());
    let sha = sha.unwrap_or_default().trim().to_owned();
    let each = seen.into_iter().map(|(test, passed_on_rerun)| Sighting {
        test,
        sha: sha.clone(),
        on: at.cx.facts.today,
        gate: at.gate.id.clone(),
        passed_on_rerun,
    });
    each.collect()
}

pub(crate) fn run(
    timed: &Timed,
    steps: std::result::Result<(), Failure>,
    at: &Run,
    (log, slow, note, sighted): super::Out,
) -> std::result::Result<(), Failure> {
    let since = SystemTime::now()
        .checked_sub(at.start.elapsed())
        .unwrap_or(SystemTime::UNIX_EPOCH);
    let first = match fresh(at.cx, timed, since) {
        Ok(first) => first,
        Err(e) => {
            writeln!(log, "{e}").ok();
            return steps.and(Err(Failure::Exit(1)));
        }
    };
    if steps.is_err() && first.iter().all(|c| c.ended != Ended::Failed) {
        return steps;
    }
    let changed = changed(at.cx).unwrap_or_else(|e| {
        writeln!(log, "changed tests: {e}").ok();
        BTreeSet::new()
    });
    let listed = listed(slow);
    let entries = flaky::entries(&at.cx.root);
    let soak = soak(at.cx, log);
    let e = Evidence {
        runs: &[],
        changed: &changed,
        slow: &listed,
        flaky: &entries,
        soak: &soak,
        budget: at.cx.config.tests.budget_secs,
        kind: kind(at.cx),
        root: &timed.root,
        today: at.cx.facts.today,
    };
    let tests = judge::rerun_set(&first, &e);
    let mut runs = vec![first.clone()];
    for _ in [1, 2].iter().filter(|_| !tests.is_empty()) {
        runs.push(again(timed, &tests, at, log)?);
    }
    let verdict = judge::verdict(&Evidence { runs: &runs, ..e });
    slow.unlisted(verdict.kept.iter().map(|t| format!("{SLOW}{t}")).collect());
    let lines = [&verdict.summary].into_iter();
    for line in lines.chain(&verdict.findings).chain(&verdict.warnings) {
        writeln!(log, "{line}").ok();
    }
    note.set(verdict.summary).ok();
    sighted.set(sightings(verdict.sighted, at)).ok();
    held(verdict.findings.is_empty())
}

pub(crate) fn slow(gate: &Gate, timed: &Timed, cx: &RunCtx) -> Result<BTreeSet<String>> {
    let Some(Step::Run { run }) = gate.steps.first() else {
        return Err(Error(format!("{}: [timed] runs one line", gate.id)));
    };
    let line = filled(run, gate, &vec![("{only}", String::new())], cx)?;
    fs::dir(&cx.out)?;
    let path = cx.out.join(format!("{}.log", gate.id.file_stem()));
    let mut log = File::create(&path).map_err(|e| Error::at(&path, e))?;
    let deadline = runner::within(gate.budget.limit());
    let since = SystemTime::now();
    runner::shell(&line, (&cx.root, &cx.gate_env(), &[]), &mut log, deadline)?;
    let cases = fresh(cx, timed, since)
        .map_err(|e| Error(format!("{}: {e}, see {}", gate.id, path.display())))?;
    let slow = cases.iter().filter(|c| c.ended != Ended::Skipped);
    let slow = slow.filter(|c| judge::over(c.took, cx.config.tests.budget_secs));
    Ok(slow.map(|c| format!("{SLOW}{}", c.id())).collect())
}

#[cfg(test)]
mod tests;
