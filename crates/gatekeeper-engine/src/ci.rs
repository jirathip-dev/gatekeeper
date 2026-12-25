use crate::{Result, fs, health};
use gatekeeper_model::{
    CacheNote, CacheTotals, Decision, GateId, GateReport, Job, JobReport, Millis, Outcome, Plan,
    Report, Skip, Timings, artifact, job_label,
};
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::Path;

/// `12.3s`.
#[must_use]
pub fn secs(t: Millis) -> String {
    format!("{}.{}s", t.0 / 1000, t.0 % 1000 / 100)
}

type Shards<'a> = [(String, &'a GateReport)];

fn by_gate(jobs: &[JobReport]) -> BTreeMap<&GateId, Vec<(String, &GateReport)>> {
    let mut gates = BTreeMap::<_, Vec<_>>::new();
    for jr in jobs {
        for g in &jr.gates {
            let label = job_label(&jr.leg, jr.shard);
            gates.entry(&g.id).or_default().push((label, g));
        }
    }
    gates
}

fn mismatch(id: &GateId, shards: &Shards) -> Option<String> {
    let selected = shards.iter();
    let selected = selected.filter_map(|(label, g)| Some((label, g.selection.as_ref()?)));
    let selected: Vec<_> = selected.collect();
    let slices = selected.iter();
    let slices = slices.map(|(_, s)| (&s.digest, s.selected, s.slice));
    let why = match torn(shards.len(), slices)? {
        Torn::Lists => {
            let short = |s: &str| s.get(..8).unwrap_or(s).to_owned();
            let each = selected.iter();
            let each = each.map(|(label, s)| format!("{label} {}", short(&s.digest)));
            let each = each.collect::<Vec<_>>().join(", ");
            format!("its shards selected different lists ({each})")
        }
        Torn::Unselected(n) => format!("{n} of its {} shards selected no list", shards.len()),
        Torn::Ran(ran, of) => format!("its shards ran {ran} of the {of} selected test files"),
    };
    Some(format!("{id}: {why}; rerun all jobs"))
}

fn save_times(dir: &Path, id: &GateId, shards: &Shards) -> Result<()> {
    let files: BTreeMap<_, _> = shards.iter().flat_map(|(_, g)| g.files.clone()).collect();
    if files.is_empty() {
        return Ok(());
    }
    let path = dir.join(format!("{}.json", id.file_stem()));
    fs::write_json(&path, &Timings { schema: 1, files })
}

#[derive(Debug, PartialEq, Eq)]
enum Torn {
    Lists,
    Unselected(usize),
    Ran(u64, u32),
}

fn torn<D: PartialEq>(
    reports: usize,
    mut slices: impl Iterator<Item = (D, u32, u32)>,
) -> Option<Torn> {
    let (digest, selected, slice) = slices.next()?;
    let (mut ran, mut shards) = (u64::from(slice), 1);
    for (other, _, slice) in slices {
        if other != digest {
            return Some(Torn::Lists);
        }
        (ran, shards) = (ran + u64::from(slice), shards + 1);
    }
    match () {
        () if shards < reports => Some(Torn::Unselected(reports - shards)),
        () if ran != u64::from(selected) => Some(Torn::Ran(ran, selected)),
        () => None,
    }
}

fn unmet(planned: &Decision, got: Option<&Outcome>) -> Option<&'static str> {
    match (planned, got) {
        (_, None) => Some("no result"),
        (_, Some(o)) if o.fails() => Some(o.word()),
        (_, Some(Outcome::Skipped(Skip::AfterFailed))) => Some("the leg it waits for did not pass"),
        (_, Some(Outcome::Skipped(Skip::EmptyShard))) => None,
        (Decision::Run, Some(Outcome::Skipped(_) | Outcome::Off(_))) => {
            Some("planned to run and did not")
        }
        _ => None,
    }
}

fn gaps(job: &Job, report: &Report) -> Vec<String> {
    let ours = |j: &&JobReport| j.leg == job.leg && j.shard == job.shard;
    let mine = report.jobs.iter().find(ours);
    let label = job_label(&job.leg, job.shard);
    let other = || format!("job {label}: its report is of another job");
    let mut found: Vec<String> = mine.is_none().then(other).into_iter().collect();
    let mut judged: Vec<&GateReport> = Vec::new();
    for p in job.gates.iter().filter(|_| mine.is_some()) {
        let got = mine.and_then(|j| j.gates.iter().find(|g| g.id == p.gate.id));
        judged.extend(got);
        let why = unmet(&p.decision, got.map(|g| &g.outcome));
        found.extend(why.map(|why| format!("{}: {why}", p.gate.id)));
    }
    for j in &report.jobs {
        let rest = j.gates.iter().filter(|g| g.outcome.fails());
        let rest = rest.filter(|g| !judged.iter().any(|seen| std::ptr::eq(*seen, *g)));
        let label = job_label(&j.leg, j.shard);
        found.extend(rest.map(|g| format!("{} in job {label}: {}", g.id, g.outcome.word())));
    }
    found
}

fn row(jr: &JobReport, g: &GateReport) -> String {
    let note = match &g.outcome {
        Outcome::Off(why) => format!("off: {why}"),
        _ => g.note.clone().unwrap_or_default(),
    };
    let (label, host) = (job_label(&jr.leg, jr.shard), jr.host.label());
    let (setup, took, budget) = (secs(jr.setup), secs(g.took), g.budget.0);
    let (id, word, proof) = (&g.id, g.outcome.word(), proved(g));
    format!(
        "| {label} | {host} | {setup} | {id} | {took} | {budget} s | {word} | {note} | {proof} |\n"
    )
}

/// # Errors
pub fn done(
    plan: &Plan,
    reports: &Path,
    (entry, timings_out): (Option<&Path>, Option<&Path>),
) -> Result<(String, Vec<String>)> {
    let mut table = String::from(
        "| job | host | setup | gate | took | budget | | note | proved by |\n|---|---|---|---|---|---|---|---|---|\n",
    );
    let mut problems = Vec::new();
    let mut selected = String::new();
    let mut jobs = Vec::new();
    for job in &plan.jobs {
        let path = reports.join(artifact(&job.leg, job.shard));
        let path = path.join("report.json");
        let label = job_label(&job.leg, job.shard);
        if !path.is_file() {
            problems.push(format!("job {label}: no report ({})", path.display()));
            continue;
        }
        let report: Report = fs::json(&path)?;
        problems.extend(gaps(job, &report));
        if let (true, Some(affected)) = (selected.is_empty(), &report.affected) {
            writeln!(selected, "\nscope: {affected}\n").ok();
        }
        for jr in &report.jobs {
            for g in jr.gates.iter().filter(|g| !g.projects.is_empty()) {
                let line = g.projects.join(" ");
                writeln!(selected, "- selected by {} in {label}: {line}", g.id).ok();
            }
            for g in &jr.gates {
                table.push_str(&row(jr, g));
            }
        }
        jobs.extend(report.jobs);
    }
    timings_out.map_or(Ok(()), fs::dir)?;
    for (id, shards) in by_gate(&jobs) {
        problems.extend(mismatch(id, &shards));
        if let Some(dir) = timings_out {
            save_times(dir, id, &shards)?;
        }
    }
    if let Some(line) = cache_line(&CacheTotals::of(jobs.iter().flat_map(|j| &j.gates))) {
        writeln!(table, "\ncache: {line}").ok();
    }
    let health = health::entry::done(&jobs, entry, timings_out)?;
    writeln!(table, "\n{health}").ok();
    table.push_str(&selected);
    Ok((table, problems))
}

/// `2 of 4 gates cached · ran 1.0s · saved 41.0s (97 %) · 1 rechecked, 0 differed · 0 refused`, when the cache did anything.
#[must_use]
pub fn cache_line(t: &CacheTotals) -> Option<String> {
    let share = t.saved.0 * 100 / (t.ran.0 + t.saved.0).max(1);
    let (ran, saved) = (secs(t.ran), secs(t.saved));
    (t.cached + t.rechecked + t.refused > 0).then(|| format!(
        "{} of {} gates cached · ran {ran} · saved {saved} ({share} %) · {} rechecked, {} differed · {} refused",
        t.cached, t.gates, t.rechecked, t.differed, t.refused
    ))
}

fn proved(g: &GateReport) -> String {
    match (&g.outcome, &g.cache) {
        (Outcome::Cached(hit), _) => hit.proof.to_string(),
        (_, Some(CacheNote::Rechecked(proof))) => format!("rechecked: {proof}"),
        (_, Some(CacheNote::Refused(why))) => format!("refused: {why:?}"),
        (_, Some(note @ CacheNote::Projects(_))) => note.split().unwrap_or_default(),
        _ => String::new(),
    }
}

#[cfg(kani)]
#[path = "../tests/proofs/fanin.rs"]
mod proofs;
