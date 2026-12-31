use super::flaky::quarantined;
use super::rerun::{PASSES, under};
use gatekeeper_model::{Case, Changed, Date, Ended, Flaky, Millis, RunKind, Secs, TestId};
use std::collections::{BTreeMap, BTreeSet};

/// A slow-list line: the gate's baseline file lists each test over budget this way.
pub const SLOW: &str = "over budget: ";

/// What a timed gate's verdict reads: its runs, the changed test code, its slow and flaky lists, the budget, the day.
pub struct Evidence<'a> {
    pub runs: &'a [Vec<Case>],
    pub changed: &'a BTreeSet<Changed>,
    pub slow: &'a BTreeSet<TestId>,
    pub flaky: &'a [Flaky],
    pub soak: &'a BTreeMap<String, String>,
    pub budget: Secs,
    pub kind: RunKind,
    pub root: &'a str,
    pub today: Date,
}

/// A timed gate's verdict: findings fail it; `kept` are the listed tests still slow, the rest are stale; `sighted` failed, then passed this many reruns on the integration branch.
#[derive(Debug, Default)]
pub struct Verdict {
    pub summary: String,
    pub findings: Vec<String>,
    pub warnings: Vec<String>,
    pub kept: BTreeSet<TestId>,
    pub sighted: Vec<(TestId, u8)>,
}

fn matches(changed: &Changed, case: &Case, root: &str) -> bool {
    let in_binary = |b: &str| case.class == b || case.class.starts_with(&format!("{b}::bin/"));
    match changed {
        Changed::TsFile(path) => under(root, &case.class) == *path,
        Changed::RustFile { binary, module } => in_binary(binary) && case.name.starts_with(module),
        Changed::RustFn {
            binary,
            module,
            name,
        } => {
            in_binary(binary)
                && case.name.starts_with(module)
                && case.name.split("::").any(|s| s == name)
        }
    }
}

fn soak_file<'a>(case: &Case, e: &Evidence<'a>) -> Option<&'a String> {
    (e.soak.get(&case.class)).or_else(|| e.soak.get(&under(e.root, &case.class)))
}

fn is_changed(case: &Case, e: &Evidence) -> bool {
    e.changed.iter().any(|c| matches(c, case, e.root))
}

#[must_use]
pub fn over(took: Millis, budget: Secs) -> bool {
    took.0 > u64::from(budget.0) * 1000
}

fn secs(t: Millis) -> String {
    format!("{}.{} s", t.0 / 1000, t.0 % 1000 / 100)
}

/// The tests to run twice more: on the integration branch the failed ones; else the changed ones.
#[must_use]
pub fn rerun_set<'a>(first: &'a [Case], e: &Evidence) -> Vec<&'a Case> {
    if e.kind == RunKind::Integration {
        return first.iter().filter(|c| c.ended == Ended::Failed).collect();
    }
    let ran = first.iter().filter(|c| c.ended != Ended::Skipped);
    let ran = ran.filter(|c| soak_file(c, e).is_none());
    ran.filter(|c| is_changed(c, e)).collect()
}

fn tolerated(f: &Flaky, line: &str) -> String {
    let issue = f.issue.map(|i| format!("#{i}"));
    let issue = issue.unwrap_or_else(|| "no issue".to_owned());
    format!("warn: quarantined until {} ({issue}): {line}", f.until())
}

fn judged(case: &Case, runs: &[&Case], e: &Evidence, out: &mut Verdict) {
    let id = case.id();
    if let Some(file) = soak_file(case, e) {
        out.findings.push(format!(
            "soak: {id} ran here, but {file} is a [tests] soak file: it runs in a nightly gate only"
        ));
        return;
    }
    let n = runs.len();
    let passed = runs.iter().filter(|c| c.ended == Ended::Passed).count();
    let line = match passed {
        0 if n > 1 => Some(format!("failed: {id} in all {n} runs")),
        0 => Some(format!("failed: {id}")),
        p if p < n => Some(format!("flaky: {id} passed {p} of {n} runs")),
        _ => None,
    };
    let held = quarantined(e.flaky, &id, e.today);
    match (line, held) {
        (None, _) => {}
        (Some(line), Some(f)) => out.warnings.push(tolerated(f, &line)),
        (Some(line), None) if passed > 0 && e.kind == RunKind::Integration => {
            out.warnings.push(format!("warn: {line}: a sighting"));
            out.sighted
                .push((id.clone(), u8::try_from(passed).unwrap_or(u8::MAX)));
        }
        (Some(line), None) => out.findings.push(line),
    }
    let fastest = runs.iter().map(|c| c.took).min().unwrap_or_default();
    let (listed, changed) = (e.slow.contains(&id), is_changed(case, e));
    if listed && fastest.0 * 2 >= u64::from(e.budget.0) * 1000 {
        out.kept.insert(id.clone());
    }
    if !over(fastest, e.budget) {
        return;
    }
    let b = e.budget.0;
    let took = secs(fastest);
    if !changed {
        let list = if listed { "listed" } else { "not listed" };
        out.warnings
            .push(format!("warn: over {b} s, {list}: {id} {took}"));
        return;
    }
    let line =
        format!("over {b} s: {id} took {took} at its fastest of {n} (changed in this change)");
    match e.kind {
        RunKind::PullRequest => out.findings.push(line),
        RunKind::Lane | RunKind::Integration => out.warnings.push(format!("warn: {line}")),
    }
}

fn done(c: &Case) -> bool {
    c.ended != Ended::Skipped
}

type Pass<'a> = BTreeMap<TestId, Vec<&'a Case>>;

fn by_id(run: &[Case]) -> Pass<'_> {
    let mut each = Pass::new();
    for case in run {
        each.entry(case.id()).or_default().push(case);
    }
    each
}

fn results(pass: &Pass, id: &TestId) -> usize {
    let got = pass.get(id).into_iter().flatten();
    got.filter(|c| done(c)).count()
}

fn missing(want: usize, pass: &Pass, id: &TestId) -> Option<String> {
    match results(pass, id) {
        n if n >= want => None,
        0 if !pass.contains_key(id) => Some("is not in the JUnit file of".to_owned()),
        0 => Some("was skipped in".to_owned()),
        n => Some(format!("has {n} of its {want} results in")),
    }
}

fn worst(pass: &Pass, id: &TestId) -> Option<Case> {
    let ran = || pass.get(id).into_iter().flatten().filter(|c| done(c));
    let one = ran().find(|c| c.ended == Ended::Failed);
    let one = one.or_else(|| ran().next())?;
    Some(Case {
        took: ran().map(|c| c.took).max().unwrap_or_default(),
        ..Case::clone(one)
    })
}

fn owed(again: &BTreeSet<TestId>, passes: &[Pass], out: &mut Verdict) -> String {
    let (mut tests, mut had) = (0, 0);
    for id in again {
        let want = passes.first().map_or(0, |first| results(first, id));
        tests += want;
        for (pass, n) in passes.iter().zip(1..) {
            had += want.min(results(pass, id));
            if let Some(why) = missing(want, pass, id) {
                out.findings.push(format!(
                    "no result: {id} {why} pass {n}, a rerun that named it"
                ));
            }
        }
    }
    match tests * PASSES {
        due if had < due => format!("{tests} due {PASSES} runs, {had} of {due} results"),
        _ => format!("{tests} run {PASSES} times"),
    }
}

fn unnamed(again: &BTreeSet<TestId>, passes: &[Pass], e: &Evidence, out: &mut Verdict) {
    for (pass, n) in passes.iter().zip(1..).skip(1) {
        for (id, got) in pass.iter().filter(|(id, _)| !again.contains(id)) {
            if got.iter().all(|c| c.ended != Ended::Failed) {
                continue;
            }
            let line = format!("failed: {id} in pass {n}, a rerun that did not name it");
            match quarantined(e.flaky, id, e.today) {
                Some(f) => out.warnings.push(tolerated(f, &line)),
                None => out.findings.push(line),
            }
        }
    }
}

/// The verdict of a timed gate's runs: the first is the whole line, the others its rerun set.
#[must_use]
pub fn verdict(e: &Evidence) -> Verdict {
    let Some(first) = e.runs.first() else {
        return Verdict::default();
    };
    let again: BTreeSet<TestId> = rerun_set(first, e).iter().map(|c| c.id()).collect();
    let passes: Vec<Pass> = e.runs.iter().map(|r| by_id(r)).collect();
    let mut out = Verdict::default();
    let owed = owed(&again, &passes, &mut out);
    unnamed(&again, &passes, e, &mut out);
    let ran: Vec<&Case> = first.iter().filter(|c| done(c)).collect();
    let mut seen = BTreeSet::new();
    for case in &ran {
        let id = case.id();
        let own = if again.contains(&id) { passes.len() } else { 1 };
        let runs = passes.iter().take(own).filter_map(|p| worst(p, &id));
        let runs: Vec<Case> = runs.collect();
        if seen.insert(id) {
            judged(case, &runs.iter().collect::<Vec<_>>(), e, &mut out);
        }
    }
    let listed = e.slow.iter().filter(|t| out.kept.contains(*t)).count();
    out.summary = format!(
        "{} tests · {owed} · {listed} over {} s listed",
        ran.len(),
        e.budget.0
    );
    out
}

#[cfg(kani)]
#[path = "../../tests/proofs/flaky.rs"]
mod proofs;
