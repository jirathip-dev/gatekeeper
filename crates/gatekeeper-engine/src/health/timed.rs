use super::judge::{self, Evidence, SLOW};
use super::place::{self, JUNIT, Place, clear};
use super::{flaky, junit, rerun, spans};
use crate::arch::any;
use crate::baseline::Baseline;
use crate::graph::cargo;
use crate::programs::Ended as Exit;
use crate::repo::Files;
use crate::run::{RunCtx, Vars, filled, held, said};
use crate::{Error, Result, fs};
use gatekeeper_model::{
    Case, Changed, Ended, Failure, Gate, Host, RunKind, Runner, Shard, Sighting, Step, TestId,
    Timed,
};
use std::cell::OnceCell;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Display;
use std::fs::File;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::time::Instant;

pub(crate) struct Run<'a> {
    pub gate: &'a Gate,
    pub cx: &'a RunCtx,
    pub vars: &'a Vars,
    pub files: &'a [String],
    pub projects: &'a [String],
    pub deadline: Instant,
}

pub(crate) fn vars(only: String, cx: &RunCtx) -> Vars {
    vec![("{only}", only), (JUNIT, place::own(cx))]
}

pub(crate) fn turn(cx: &RunCtx) -> Result<File> {
    fs::lock(&cx.root)
}

fn report(cx: &RunCtx, timed: &Timed, (at, printed): (&Place, &Path)) -> Result<Vec<Case>> {
    let bad = |e: &dyn Display| Error(format!("{}: {e}", timed.junit));
    let own = at.file(cx, timed)?;
    if own.symlink_metadata().is_ok_and(|m| !m.is_file()) {
        return Err(bad(&"not a regular file"));
    }
    let text = fs::read_opt(own)?;
    let text = text.ok_or_else(|| bad(&"not written by this run"))?;
    if !junit::is_of(timed.runner, (&text, own), &fs::lossy(printed)?) {
        return Err(bad(&"written by another run"));
    }
    if own != at.kept {
        fs::remove_file(&at.kept)?;
        fs::write(&at.kept, &text)?;
    }
    junit::read(&text).map_err(|e| bad(&e))
}

pub(crate) fn printed(gate: &Gate, cx: &RunCtx) -> PathBuf {
    cx.out.join(format!("{}.log", gate.id.file_stem()))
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
    let touched = spans::hunks(&cx.repo.diff(base, true)?);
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
    let mut files = cx.repo.files(Files::Tracked).unwrap_or_else(|e| {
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

fn call(
    timed: &Timed,
    (tests, excludes): (&[&Case], &[String]),
    at: &Run,
    log: &mut File,
) -> std::result::Result<Vec<Case>, Failure> {
    let Some(Step::Run { run }) = at.gate.steps.first() else {
        return Err(Failure::Exit(1));
    };
    let mut vars = at.vars.clone();
    for (var, value) in &mut vars {
        match *var {
            "{only}" => *value = rerun::without(rerun::only(timed.runner, tests), excludes),
            JUNIT => *value = place::own(at.cx),
            "{shard}" => *value = Shard::ONE.to_string(),
            "{report}" => value.push_str(".rerun"),
            _ => {}
        }
    }
    let run = rerun::narrowed(timed.runner, run);
    let files = match at.gate.select {
        Some(_) => [&rerun::files(tests, &timed.root), excludes].concat(),
        None => Vec::new(),
    };
    let own = format!("{}.rerun.log", at.gate.id.file_stem());
    let own = at.cx.out.join(own);
    let ran = filled(&run, at.gate, &vars, at.cx).and_then(|line| {
        let cleared = clear(at.cx, timed, &vars)?;
        let env = at.cx.gate_env();
        let to = (&*at.cx.root, &env[..], &files[..], true);
        let mut to_own = fs::new_file(&own)?;
        let ended = (at.cx.programs).shell(&line, to, &mut to_own, at.deadline);
        write!(log, "{}", fs::lossy(&own)?).ok();
        Ok((ended?, cleared))
    });
    let cases = match ran {
        Ok((Exit::Timeout, _)) => return Err(Failure::Timeout),
        Ok((Exit::Exit(code), cleared)) => {
            report(at.cx, timed, (&cleared, &own)).map(|cases| (code, cases))
        }
        Err(e) => Err(e),
    };
    let (code, cases) = cases.map_err(|e| said(log, e, Failure::Exit(1)))?;
    rerun::kept(tests, cases, code).map_err(|e| said(log, e, Failure::Exit(code)))
}

fn known(timed: &Timed, first: &[Case], cx: &RunCtx) -> Result<(String, BTreeSet<String>)> {
    let root = cx.root.canonicalize().map_err(|e| Error::at(&cx.root, e))?;
    let mut files = BTreeSet::new();
    if timed.runner == Runner::Vitest {
        files.extend(cx.repo.files(Files::Both)?);
        files.extend(first.iter().map(|c| rerun::under(&timed.root, &c.class)));
    }
    Ok((root.to_string_lossy().into_owned(), files))
}

fn passes(
    timed: &Timed,
    first: &[Case],
    tests: &[&Case],
    at: &Run,
    (log, note): (&mut File, &OnceCell<String>),
) -> std::result::Result<Vec<Vec<Case>>, Failure> {
    let mut runs = vec![first.to_vec()];
    if tests.is_empty() {
        return Ok(runs);
    }
    let known = known(timed, first, at.cx);
    let (root, files) = known.map_err(|e| said(log, e, Failure::Exit(1)))?;
    let calls = rerun::calls(timed.runner, tests).into_iter().map(|part| {
        let named = rerun::files(&part, &timed.root);
        let excludes = rerun::excludes(&named, &files, &root);
        (part, excludes)
    });
    let calls: Vec<_> = calls.collect();
    for pass in 2..=rerun::PASSES {
        let mut ran = Vec::new();
        for (part, excludes) in &calls {
            match call(timed, (part, excludes), at, log) {
                Ok(cases) => ran.extend(cases),
                Err(Failure::Timeout) => {
                    runs.push(ran);
                    let line = rerun::killed(pass, tests.len(), &runs);
                    writeln!(log, "{line}").ok();
                    note.set(line).ok();
                    return Err(Failure::Timeout);
                }
                Err(e) => return Err(e),
            }
        }
        runs.push(ran);
    }
    Ok(runs)
}

fn listed(listed: &Baseline) -> BTreeSet<TestId> {
    let slow = listed.listed().filter_map(|l| l.strip_prefix(SLOW));
    slow.map(|t| TestId(t.to_owned())).collect()
}

fn sightings(seen: Vec<(TestId, u8)>, at: &Run) -> Vec<Sighting> {
    let head = at.cx.facts.head.clone();
    let sha = head.or_else(|| at.cx.repo.head().ok()).unwrap_or_default();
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
    (timed, cleared): (&Timed, &Place),
    steps: std::result::Result<(), Failure>,
    at: &Run,
    (log, slow, note, sighted): super::Out,
) -> std::result::Result<(), Failure> {
    let printed = printed(at.gate, at.cx);
    let first = match report(at.cx, timed, (cleared, &printed)) {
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
    let runs = passes(timed, &first, &tests, at, (log, note))?;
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
    let vars = vars(String::new(), cx);
    let line = filled(run, gate, &vars, cx)?;
    let _turn = turn(cx)?;
    let cleared = clear(cx, timed, &vars)?;
    fs::dir(&cx.out)?;
    let path = printed(gate, cx);
    let mut log = fs::new_file(&path)?;
    let deadline = cx.programs.now() + gate.budget.limit();
    let env = cx.gate_env();
    let at = (&*cx.root, &env[..], &[][..], true);
    cx.programs.shell(&line, at, &mut log, deadline)?;
    let cases = report(cx, timed, (&cleared, &path))
        .map_err(|e| Error(format!("{}: {e}, see {}", gate.id, path.display())))?;
    let slow = cases.iter().filter(|c| c.ended != Ended::Skipped);
    let slow = slow.filter(|c| judge::over(c.took, cx.config.tests.budget_secs));
    Ok(slow.map(|c| format!("{SLOW}{}", c.id())).collect())
}

#[cfg(test)]
mod tests;
