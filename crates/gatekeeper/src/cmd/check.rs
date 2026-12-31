use crate::Caller;
use crate::cli::{self, Args};
use gatekeeper_engine::ci::{self, secs};
use gatekeeper_engine::run::{self, RunCtx};
use gatekeeper_engine::{Error, Result, VERSION, config, plan, scope};
use gatekeeper_model::{
    CacheMode, CacheNote, CacheTotals, FailLines, Failure, Gate, GateReport, Host, Kept, Outcome,
    Plan, Trigger, Widened, job_label,
};
use std::path::{Path, PathBuf};

fn log_lines(root: &Path, log: &str, limit: FailLines) -> Vec<String> {
    let text = std::fs::read_to_string(root.join(log)).unwrap_or_default();
    let lines = text.lines().filter(|l| !l.trim().is_empty());
    let mut lines: Vec<String> = lines.map(str::to_owned).collect();
    if let FailLines::First(n) = limit
        && lines.len() > n
    {
        let left = lines.len() - n;
        lines.truncate(n);
        lines.push(format!("… {left} more lines: {log}"));
    }
    lines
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

fn kept_line(gate: &Gate, dir: &str, kept: &Kept) -> String {
    let (name, n) = (&kept.name, kept.files.len());
    if n > 0 {
        return format!("files: {name} ({n}) {dir}/files/{name}/");
    }
    let mine = gate.uploads.iter().filter(|u| u.name == *name);
    let globs = mine.flat_map(|u| u.paths.iter().map(ToString::to_string));
    let globs = globs.collect::<Vec<_>>().join(" ");
    format!("files: {name} (0) nothing matched {globs}")
}

fn remedy(gate: &Gate, r: &GateReport) -> String {
    match r.outcome {
        Outcome::OverBudget => format!(
            "over: it passed but ran past its {}s budget: raise `\"{}\" = <secs>` under [budgets] in {}",
            r.budget.0,
            r.id,
            config::PATH
        ),
        _ => format!("fix: {}", gate.fix),
    }
}

fn details(root: &Path, limit: FailLines, gate: &Gate, r: &GateReport) -> Vec<String> {
    let dir = r.log.rsplit_once('/').map_or("", |(d, _)| d);
    let mut lines = Vec::new();
    if !r.projects.is_empty() {
        lines.push(format!("selected: {}", r.projects.join(" ")));
    }
    lines.extend(r.note.clone());
    if gate.select.is_some() && r.note.is_some() {
        lines.push(format!("list: {dir}/{}.selection.json", r.id.file_stem()));
    }
    lines.extend(cache_lines(r));
    lines.extend(r.kept.iter().map(|k| kept_line(gate, dir, k)));
    if r.outcome.fails() {
        lines.extend(log_lines(root, &r.log, limit));
        lines.push(remedy(gate, r));
        lines.push(format!(
            "log: {}   rerun: ./.gatekeeper/run check --gate {}",
            r.log, r.id
        ));
    }
    lines
}

fn show(caller: &Caller, limit: FailLines, gate: &Gate, r: &GateReport) {
    let budget = r.budget.0;
    let (rest, ran) = match &r.outcome {
        Outcome::Skipped(why) => (format!("{:>16}  {why}", ""), false),
        Outcome::Off(why) => (format!("{:>16}  off: {why}", ""), false),
        Outcome::Cached(hit) => {
            let (took, proof) = (secs(hit.took), &hit.proof);
            (format!("({took}) / {budget:>4}s   {proof}"), false)
        }
        _ => (format!("{:>6} / {budget:>4}s", secs(r.took)), true),
    };
    caller.say_gate(r.outcome.word(), &r.id, rest);
    if ran {
        for line in details(&caller.root, limit, gate, r) {
            caller.say(&format!("      {line}"));
        }
    }
}

fn prepare(args: &Args, caller: &Caller) -> Result<(Plan, RunCtx, CacheMode)> {
    let root = &*caller.root;
    let config = config::load(root)?;
    let host = args.host(root);
    let given = args.value("--base").map(str::to_owned);
    let pushed = host != Host::Lane && given.is_none();
    let tip = given
        .is_none()
        .then(|| format!("origin/{}", config.integration));
    let base = given.or_else(|| caller.repo.merge_base(&[tip.as_deref()?, "HEAD"]).ok());
    let mut filter = args.filter(caller)?;
    filter.trigger = match &base {
        _ if args.has("--all") => Trigger::Everything(Widened::Forced),
        _ if pushed => Trigger::Everything(Widened::NotAPullRequest),
        None => Trigger::Everything(Widened::NoBase),
        Some(b) => Trigger::Change(scope::changed(&*caller.repo, b)?),
    };
    let plan = plan::repo(&config, root, &|_| host, &filter)?;
    let (mode, results) = cli::results(&config, args, caller)?;
    let mut cx = caller.lane(config)?;
    cx.base = base;
    cx.facts.tip = tip;
    cx.pr_body = args.value("--pr-body").map(PathBuf::from);
    cx.after_reports = args.value("--after-reports").map(|d| root.join(d));
    cx.timings = args.value("--timings").map(|d| root.join(d));
    cx.results = results;
    cx.host = host;
    cx.job_start = caller.job_start();
    if let Some(limit) = args.value("--fail-lines") {
        cx.config.report.fail_lines = limit
            .parse()
            .map_err(|e| Error(format!("--fail-lines: {e}")))?;
    }
    Ok((plan, cx, mode))
}

const VALUED: [&str; 12] = [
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
    "--fail-lines",
];

fn header(caller: &Caller, plan: &Plan, cx: &RunCtx, mode: &CacheMode) {
    let legs = plan.jobs.iter().map(|j| job_label(&j.leg, j.shard));
    let base = cx
        .base
        .as_deref()
        .map_or("none", |b| b.get(..12).unwrap_or(b));
    let scope = match &plan.trigger {
        Trigger::Change(files) => format!("{} files changed", files.len()),
        Trigger::Everything(_) => "every gate".to_owned(),
    };
    caller.say(&format!(
        "gatekeeper {VERSION} · legs {} · base {base} · {scope} · host {} · {mode}",
        legs.collect::<Vec<_>>().join(" "),
        cx.host.label()
    ));
    if let Some(affected) = &plan.affected {
        caller.say(&format!("scope: {affected}"));
    }
}

/// `check [--pack P] [--leg L] [--shard I/N] [--gate ID] [--base REV] [--pr-body FILE] [--after-reports DIR] [--results DIR] [--timings DIR] [--fail-lines N|all] [--all] [--no-cache] [--nightly] [--ci [--pr N | --push BRANCH]]`.
pub fn run(args: &[String], caller: &Caller) -> Result<u8> {
    let args = Args::parse(args, &VALUED, &["--all", "--no-cache", "--nightly", "--ci"])?;
    let (plan, cx, mode) = prepare(&args, caller)?;
    header(caller, &plan, &cx, &mode);
    let limit = cx.config.report.fail_lines;
    let report = run::run(&plan, &cx, &mut |gate, r| show(caller, limit, gate, r))?;
    let gates = report.jobs.iter().flat_map(|j| &j.gates);
    let failed = gates.clone().filter(|g| g.outcome.fails());
    let failed: Vec<String> = failed.map(|g| g.id.to_string()).collect();
    let setup = report.jobs.first();
    let setup = setup.map_or_else(String::new, |j| secs(j.setup));
    let cached = ci::cache_line(&CacheTotals::of(gates.clone()));
    let cached = cached.map_or_else(String::new, |l| format!(" · {l}"));
    let said = if failed.is_empty() {
        format!("{} gates passed", gates.count())
    } else {
        format!("{} failed: {}", failed.len(), failed.join(", "))
    };
    caller.say(&format!("{said}{cached} · setup {setup}"));
    Ok(cli::exit(!failed.is_empty()))
}
