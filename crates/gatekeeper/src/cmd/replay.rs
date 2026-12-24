use crate::cli::{self, Args, say};
use gatekeeper_engine::select::replay::{self, Picked, Replay, ReplayRun};
use gatekeeper_engine::{Error, Result, config, fs, run};
use gatekeeper_model::GateId;
use std::process::ExitCode;

fn runs(path: &str) -> Result<Vec<ReplayRun>> {
    let text = std::fs::read_to_string(path).map_err(|e| Error(format!("--runs {path}: {e}")))?;
    let lines = text
        .lines()
        .enumerate()
        .filter(|(_, l)| !l.trim().is_empty());
    let parse = |(i, l): (usize, &str)| {
        serde_json::from_str(l).map_err(|e| Error(format!("{path}:{}: {e}", i + 1)))
    };
    lines.map(parse).collect()
}

fn row(cells: [&str; 10]) -> String {
    let [
        pr,
        head,
        changed,
        ours,
        theirs,
        more,
        less,
        failed,
        missed,
        other,
    ] = cells;
    format!(
        "| {pr:<4} | {head:<7} | {changed:>7} | {ours:<19} | {theirs:<10} | {more:>15} | {less:>10} | {failed:>6} | {missed:>18} | {other:>5} |"
    )
}

fn side(picked: &Picked, universe: usize) -> String {
    match picked.full.as_deref() {
        None => picked.selected.to_string(),
        Some("all") => format!("all ({universe})"),
        Some(why) => format!("all: {why}"),
    }
}

fn percent(n: usize, of: usize) -> String {
    let permille = n * 1000 / of.max(1);
    format!("{}.{} %", permille / 10, permille % 10)
}

const HEAD: [&str; 10] = [
    "pr",
    "head",
    "changed",
    "gatekeeper",
    "other",
    "only gatekeeper",
    "only other",
    "failed",
    "missed: gatekeeper",
    "other",
];

fn report(r: &Replay) -> Vec<String> {
    let mut lines = vec![row(HEAD)];
    let mut missed = Vec::new();
    for run in &r.runs {
        let short = run.head.get(..7).unwrap_or(&run.head);
        let n = |set: &std::collections::BTreeSet<_>| set.len().to_string();
        let cells = [
            run.pr.to_string(),
            short.to_owned(),
            run.changed.to_string(),
            side(&run.gatekeeper, run.universe),
            side(&run.other, run.universe),
            n(&run.only_gatekeeper),
            n(&run.only_other),
            n(&run.failed),
            n(&run.missed_gatekeeper),
            n(&run.missed_other),
        ];
        lines.push(row(cells.each_ref().map(String::as_str)));
        let by = [
            ("gatekeeper", &run.missed_gatekeeper),
            ("other", &run.missed_other),
        ];
        for (who, files) in by {
            for file in files {
                missed.push(format!("missed by {who}: pr {} {short} {}", run.pr, file.0));
            }
        }
    }
    let t = &r.totals;
    let (ours, theirs) = (&t.gatekeeper, &t.other);
    lines.push(format!(
        "totals: gatekeeper {} file runs ({}), {} full · other {} ({}), {} full · missed: gatekeeper {}, other {}",
        ours.selected,
        percent(ours.selected, t.file_runs),
        ours.full,
        theirs.selected,
        percent(theirs.selected, t.file_runs),
        theirs.full,
        ours.missed,
        theirs.missed
    ));
    let by =
        t.by.iter()
            .map(|(name, n)| format!("{} {n}", name.replace('-', " ")));
    lines.push(format!("by rule: {}", by.collect::<Vec<_>>().join(" · ")));
    lines.extend(missed);
    lines
}

/// `replay --gate ID --runs FILE --other CMD`: both selectors over each listed run; exit 1 when gatekeeper missed a failure.
pub fn run(args: &[String]) -> Result<ExitCode> {
    let args = Args::parse(args, &["--gate", "--runs", "--other"], &[])?;
    let need = |flag| args.need("replay", flag, "");
    let root = cli::root()?;
    let gate = GateId::try_from(need("--gate")?.to_owned())?;
    let runs = runs(need("--runs")?)?;
    let config = config::load(&root)?;
    let r = replay::replay(&config, &root, &gate, &runs, need("--other")?)?;
    let mut lines = report(&r);
    let dir = run::out_dir(&root).join("replay");
    fs::write_json(&dir.join("replay.json"), &r)?;
    let universe = r.runs.last().map_or(0, |run| run.universe);
    let t = &r.totals;
    say(&format!(
        "replay {gate} · {} runs of {} pull requests · {universe} test files",
        t.runs, t.pull_requests
    ));
    for line in &lines {
        say(line);
    }
    lines.insert(1, row(["---"; 10]));
    fs::write(&dir.join("replay.md"), lines.join("\n") + "\n")?;
    say("wrote target/gatekeeper/replay/replay.json and replay.md");
    Ok(cli::exit(t.gatekeeper.missed > 0))
}
