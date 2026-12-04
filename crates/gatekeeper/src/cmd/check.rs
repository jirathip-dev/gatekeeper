use crate::cli::{self, Args, say};
use gatekeeper_engine::ci::{self, secs};
use gatekeeper_engine::run::{self, RunCtx};
use gatekeeper_engine::{Error, VERSION, config, plan, scope};
use gatekeeper_model::{
    CacheMode, CacheNote, CacheTotals, Failure, Gate, GateReport, Host, Outcome, Plan, Trigger,
    Widened, job_label,
};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

fn tail(root: &Path, log: &str) -> Vec<String> {
    let text = std::fs::read_to_string(root.join(log)).unwrap_or_default();
    let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
    let from = lines.len().saturating_sub(5);
    lines.iter().skip(from).map(|l| (*l).to_owned()).collect()
}

fn cache_lines(r: &GateReport) -> Vec<String> {
    match (&r.outcome, &r.cache) {
        (Outcome::Failed(Failure::CacheMismatch(proof)), _) => vec![
            format!("cached pass does not hold: it passed in {proof} with the same key and fails now:"),
            "the gate reads something it does not declare. Add it to `paths`, or set `cache = false`.".into(),
        ],
        (_, Some(CacheNote::Rechecked(proof))) => vec![format!("rechecked: cached by {proof}")],
        (_, Some(CacheNote::Refused(why))) => vec![format!("a cached record was refused: {why:?}")],
        (_, Some(note @ CacheNote::Projects(_))) => note.split().map(|s| format!("projects: {s}")).into_iter().collect(),
        _ => Vec::new(),
    }
}

fn notes(gate: &Gate, r: &GateReport) -> Vec<String> {
    let dir = r.log.rsplit_once('/').map_or("", |(d, _)| d);
    let stem = r.id.file_stem();
    let list = (gate.select.is_some() && r.note.is_some())
        .then(|| format!("list: {dir}/{stem}.selection.json"));
    let notes = r.note.iter().cloned().chain(list);
    notes.chain(cache_lines(r)).collect()
}

fn remedy(gate: &Gate, r: &GateReport) -> String {
    match r.outcome {
        Outcome::OverBudget => format!(
            "      over: it passed but ran past its {}s budget: raise `\"{}\" = <secs>` under [budgets] in {}",
            r.budget.0,
            r.id,
            config::PATH
        ),
        _ => format!("      fix: {}", gate.fix),
    }
}

fn show(root: &Path, gate: &Gate, r: &GateReport) {
    let word = r.outcome.word();
    match &r.outcome {
        Outcome::Skipped(why) => say(&format!("{word:<5} {:<18} {:>16}  {why}", r.id, "")),
        Outcome::Off(why) => say(&format!("{word:<5} {:<18} {:>16}  off: {why}", r.id, "")),
        Outcome::Cached(hit) => say(&format!(
            "{word} {:<17} ({}) / {:>4}s   {}",
            r.id,
            secs(hit.took),
            r.budget.0,
            hit.proof
        )),
        outcome => {
            say(&format!(
                "{word:<5} {:<18} {:>6} / {:>4}s",
                r.id,
                secs(r.took),
                r.budget.0
            ));
            if !r.projects.is_empty() {
                say(&format!("      selected: {}", r.projects.join(" ")));
            }
            for line in notes(gate, r) {
                say(&format!("      {line}"));
            }
            for kept in &r.kept {
                let dir = format!(
                    "{}/files/{}/",
                    r.log.rsplit_once('/').map_or("", |(d, _)| d),
                    kept.name
                );
                let globs: Vec<String> = gate
                    .uploads
                    .iter()
                    .filter(|u| u.name == kept.name)
                    .flat_map(|u| u.paths.iter().map(ToString::to_string))
                    .collect();
                match kept.files.len() {
                    0 => say(&format!(
                        "      files: {} (0) nothing matched {}",
                        kept.name,
                        globs.join(" ")
                    )),
                    n => say(&format!("      files: {} ({n}) {dir}", kept.name)),
                }
            }
            if outcome.fails() {
                for line in tail(root, &r.log) {
                    say(&format!("      {line}"));
                }
                say(&remedy(gate, r));
                say(&format!(
                    "      log: {}   rerun: ./.gatekeeper/run check --gate {}",
                    r.log, r.id
                ));
            }
        }
    }
}

fn prepare(args: &Args, root: &Path) -> Result<(Plan, RunCtx, Option<usize>, CacheMode), Error> {
    let config = config::load(root)?;
    let host = args.host(root);
    let given = args.value("--base").map(str::to_owned);
    let pushed = host != Host::Lane && given.is_none();
    let base = given.or_else(|| run::default_base(root, &config.integration));
    let mut filter = args.filter()?;
    filter.trigger = match &base {
        _ if args.has("--all") => Trigger::Everything(Widened::Forced),
        _ if pushed => Trigger::Everything(Widened::NotAPullRequest),
        None => Trigger::Everything(Widened::NoBase),
        Some(b) => Trigger::Change(scope::changed(root, b)?),
    };
    let plan = plan::repo(&config, root, &|_| host, &filter)?;
    let (mode, results) = cli::results(&config, args, root)?;
    let mut cx = RunCtx::lane(root, &cli::cache());
    cx.facts = cli::facts(root)?;
    cx.base = base;
    cx.pr_body = args.value("--pr-body").map(PathBuf::from);
    cx.after_reports = args.value("--after-reports").map(PathBuf::from);
    cx.timings = args.value("--timings").map(PathBuf::from);
    cx.results = results;
    cx.host = host;
    cx.job_start = cli::job_start();
    cx.tools = config::tools(&config, root);
    cx.config = config;
    let changed = match filter.trigger {
        Trigger::Change(files) => Some(files.len()),
        Trigger::Everything(_) => None,
    };
    Ok((plan, cx, changed, mode))
}

const VALUED: [&str; 11] = [
    "--results",
    "--pack",
    "--leg",
    "--shard",
    "--gate",
    "--base",
    "--pr-body",
    "--after-reports",
    "--timings",
    "--pr",
    "--push",
];

fn header(plan: &Plan, cx: &RunCtx, changed: Option<usize>, mode: &CacheMode) {
    let legs = plan.jobs.iter().map(|j| job_label(&j.leg, j.shard));
    let base = cx
        .base
        .as_deref()
        .map_or("none", |b| b.get(..12).unwrap_or(b));
    let scope = changed.map_or("every gate".to_owned(), |n| format!("{n} files changed"));
    say(&format!(
        "gatekeeper {VERSION} · legs {} · base {base} · {scope} · host {} · {mode}",
        legs.collect::<Vec<_>>().join(" "),
        cx.host.label()
    ));
    if let Some(affected) = &plan.affected {
        say(&format!("scope: {affected}"));
    }
}

/// `check [--pack P] [--leg L] [--shard I/N] [--gate ID] [--base REV] [--pr-body FILE] [--after-reports DIR] [--results DIR] [--timings DIR] [--all] [--no-cache] [--nightly] [--ci [--pr N | --push BRANCH]]`.
pub fn run(args: &[String]) -> ExitCode {
    let parsed = Args::parse(args, &VALUED, &["--all", "--no-cache", "--nightly", "--ci"]);
    let root = match cli::root() {
        Ok(root) => root,
        Err(e) => return cli::usage_error(&e),
    };
    let (plan, cx, changed, mode) = match parsed.and_then(|a| prepare(&a, &root)) {
        Ok(ready) => ready,
        Err(e) => return cli::usage_error(&e),
    };
    header(&plan, &cx, changed, &mode);
    let report = match run::run(&plan, &cx, &mut |gate, r| show(&root, gate, r)) {
        Ok(report) => report,
        Err(e) => return cli::usage_error(&e),
    };
    let gates = report.jobs.iter().flat_map(|j| &j.gates);
    let failed: Vec<String> = gates
        .clone()
        .filter(|g| g.outcome.fails())
        .map(|g| g.id.to_string())
        .collect();
    let setup = report
        .jobs
        .first()
        .map_or_else(String::new, |j| secs(j.setup));
    let cached = ci::cache_line(&CacheTotals::of(gates.clone()));
    let cached = cached.map_or_else(String::new, |l| format!(" · {l}"));
    if failed.is_empty() {
        say(&format!(
            "{} gates passed{cached} · setup {setup}",
            gates.count()
        ));
    } else {
        say(&format!(
            "{} failed: {}{cached} · setup {setup}",
            failed.len(),
            failed.join(", ")
        ));
    }
    cli::exit(!failed.is_empty())
}
