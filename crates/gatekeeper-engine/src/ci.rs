use crate::{Result, fs, health};
use gatekeeper_model::{
    CacheNote, CacheTotals, GateId, GateReport, JobReport, Millis, Outcome, Plan, Report, Timings,
    artifact, job_label,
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
    let (_, first) = selected.first()?;
    if selected.iter().any(|(_, s)| s.digest != first.digest) {
        let short = |s: &str| s.get(..8).unwrap_or(s).to_owned();
        let each = selected.iter();
        let each = each.map(|(label, s)| format!("{label} {}", short(&s.digest)));
        return Some(format!(
            "{id}: its shards selected different lists ({}); rerun all jobs",
            each.collect::<Vec<_>>().join(", ")
        ));
    }
    let ran: u32 = selected.iter().map(|(_, s)| s.slice).sum();
    (selected.len() == shards.len() && first.selected != ran).then(|| {
        format!(
            "{id}: its shards ran {ran} of the {} selected test files; rerun all jobs",
            first.selected
        )
    })
}

fn save_times(dir: &Path, id: &GateId, shards: &Shards) -> Result<()> {
    let files: BTreeMap<_, _> = shards.iter().flat_map(|(_, g)| g.files.clone()).collect();
    if files.is_empty() {
        return Ok(());
    }
    let path = dir.join(format!("{}.json", id.file_stem()));
    fs::write_json(&path, &Timings { schema: 1, files })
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
                if g.outcome.fails() {
                    problems.push(format!("{}: {}", g.id, g.outcome.word()));
                }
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
