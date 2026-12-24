mod readers;
pub mod replay;
mod rules;
mod split;
pub mod vitest;

pub use rules::select;
pub use split::split;

use crate::fetch::sha256_hex;
use crate::run::{RunCtx, Vars};
use crate::runner::{self, Ended};
use crate::{Error, Result, fs};
use gatekeeper_model::{
    Evidence, Failure, Files, Full, GateId, GateReport, Graph, Millis, Outcome, Plan, Planned,
    Select, Selected, Selection, Shard, Skip, TestFile, Timings, Trigger, TsPack, Why, Widened,
};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::fs::File;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// A `[select]` gate's test files for this job: its `{files}`, their digest in the key, the selection line.
pub struct Picked {
    pub files: Vec<String>,
    pub digest: String,
    pub note: String,
    pub start: Instant,
    pub report: PathBuf,
    pub selected: Selected,
}

impl Picked {
    pub(crate) fn vars(&self) -> Vars {
        vec![
            ("{files}", "\"$@\"".to_owned()),
            ("{report}", self.report.to_string_lossy().into_owned()),
        ]
    }
}

#[derive(Serialize)]
struct Written<'a> {
    gate: &'a GateId,
    base: Option<&'a str>,
    universe: usize,
    digest: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    full: Option<&'a Full>,
    files: BTreeMap<&'a TestFile, &'a BTreeSet<Why>>,
}

const UNREASONED: &BTreeSet<Why> = &BTreeSet::new();

type Family = fn(&Why) -> bool;

const FAMILIES: [(&str, Family); 5] = [
    ("closure", |w| matches!(w, Why::Closure)),
    ("always", |w| matches!(w, Why::Always(_))),
    ("readers", |w| matches!(w, Why::Reads(_))),
    ("project-readers", |w| matches!(w, Why::NamesProject(_))),
    ("widened", |w| matches!(w, Why::Widened(_))),
];

fn by(files: &Files) -> impl Iterator<Item = (&'static str, usize)> + '_ {
    let count = move |(name, is): (_, Family)| {
        let picked = files.reasons().values();
        (name, picked.filter(|whys| whys.iter().any(is)).count())
    };
    FAMILIES.into_iter().map(count).filter(|(_, n)| *n > 0)
}

fn line(selection: &Selection, universe: usize, took: Duration) -> String {
    let why = match selection {
        Selection::Full(Full::File(path)) => format!("`{path}` changed (full)"),
        Selection::Full(Full::Empty) => "no rule selected a test".into(),
        Selection::Full(Full::NotAChange(widened)) => match widened {
            Widened::Forced => "--all or scope full".into(),
            Widened::NotAPullRequest => "not a change".into(),
            Widened::NoBase => "no base to diff".into(),
            Widened::OutsideEveryProject(path) => format!("`{path}` is outside every project"),
        },
        Selection::Files(files) => {
            let by: Vec<String> = by(files).map(|(name, n)| format!("{name} {n}")).collect();
            let secs = crate::ci::secs(Millis::from(took));
            let n = files.reasons().len();
            return format!(
                "selected {n} of {universe} test files in {secs}: {}",
                by.join(" · ")
            );
        }
    };
    format!("selected all {universe} test files: {why}")
}

fn tally(selection: &Selection) -> BTreeMap<String, u32> {
    let Selection::Files(files) = selection else {
        return BTreeMap::new();
    };
    let by = by(files).map(|(name, n)| (name.to_owned(), count(n)));
    by.collect()
}

fn count(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

fn recorded(cx: &RunCtx, gate: &GateId) -> Result<Timings> {
    let Some(dir) = &cx.timings else {
        return Ok(Timings::default());
    };
    let path = dir.join(format!("{}.json", gate.file_stem()));
    if path.is_file() {
        fs::json(&path)
    } else {
        Ok(Timings::default())
    }
}

fn gather(
    (select, ts): (&Select, Option<&TsPack>),
    (trigger, graph): (&Trigger, &Graph),
    (root, env, base): (&Path, &[(String, String)], Option<&str>),
    (log, deadline): (&mut File, Instant),
) -> Result<(BTreeSet<TestFile>, Selection)> {
    let ts = ts.ok_or_else(|| Error("[select] needs [ts]".into()))?;
    match runner::shell(&ts.install, (root, env, &[]), log, deadline)? {
        Ended::Exit(0) => {}
        ended => return Err(Error(format!("[ts] install `{}`: {ended:?}", ts.install))),
    }
    let universe = vitest::list(root, &select.vitest, None)?;
    let closure = match (trigger, base) {
        (Trigger::Everything(_), _) => BTreeSet::new(),
        (Trigger::Change(_), Some(base)) => vitest::list(root, &select.vitest, Some(base))?,
        (Trigger::Change(_), None) => return Err(Error("a change with no base to list".into())),
    };
    let texts = universe.iter();
    let texts = texts.map(|t| Ok((t.clone(), fs::read(&root.join(&t.0))?)));
    let texts = texts.collect::<Result<_>>()?;
    let ev = Evidence {
        universe: &universe,
        closure: &closure,
        texts: &texts,
        graph,
    };
    let selection = rules::select(trigger, select, &ev);
    Ok((universe, selection))
}

fn chosen(
    planned: &Planned,
    select: &Select,
    (plan, cx, shard): (&Plan, &RunCtx, Shard),
    (log, start): (&mut File, Instant),
) -> Result<Picked> {
    let gate = &planned.gate;
    let deadline = start + Duration::from_secs(u64::from(gate.budget.0).max(1) * 5);
    let (universe, selection) = gather(
        (select, cx.config.ts.as_ref()),
        (&plan.trigger, &plan.workspace.graph),
        (&cx.root, &cx.gate_env(), cx.base.as_deref()),
        (log, deadline),
    )?;
    let every = universe.iter().map(|t| (t, UNREASONED));
    let (full, listed): (_, BTreeMap<_, _>) = match &selection {
        Selection::Full(full) => (Some(full), every.collect()),
        Selection::Files(f) => (None, f.reasons().iter().collect()),
    };
    let all: BTreeSet<TestFile> = listed.keys().map(|t| (*t).clone()).collect();
    let timings = recorded(cx, &gate.id)?;
    let split_by = serde_json::to_string(&timings)?;
    let whole: Vec<&str> = all.iter().map(|t| t.0.as_str()).collect();
    let digest = sha256_hex(format!("{}\n{split_by}", whole.join("\n")).as_bytes());
    let files = split(&all, &timings, shard).into_iter().map(|t| t.0);
    let files: Vec<String> = files.collect();
    let written = Written {
        gate: &gate.id,
        base: cx.base.as_deref(),
        universe: universe.len(),
        digest: &digest,
        full,
        files: listed,
    };
    let stem = cx.out.join(gate.id.file_stem());
    fs::write_json(&stem.with_extension("selection.json"), &written)?;
    let mut note = line(&selection, universe.len(), start.elapsed());
    if shard.of.get() > 1 {
        write!(note, " · shard {shard} runs {}", files.len()).ok();
    }
    let report = stem.with_extension("vitest.json");
    fs::remove_file(&report)?;
    Ok(Picked {
        digest: sha256_hex(files.join("\n").as_bytes()),
        selected: Selected {
            universe: count(universe.len()),
            selected: count(all.len()),
            slice: count(files.len()),
            full: full.cloned(),
            by: tally(&selection),
            digest,
            took: start.elapsed().into(),
        },
        files,
        note,
        start,
        report,
    })
}

pub(crate) fn pick(
    planned: &Planned,
    (plan, shard): (&Plan, Shard),
    cx: &RunCtx,
) -> std::result::Result<Option<Picked>, Box<GateReport>> {
    let Some(select) = &planned.gate.select else {
        return Ok(None);
    };
    let start = Instant::now();
    let path = format!("{}.select.log", planned.gate.id.file_stem());
    let path = cx.out.join(path);
    let log = File::create(&path).map_err(|e| Error::at(&path, e));
    let picked = log.and_then(|mut log| {
        let picked = chosen(planned, select, (plan, cx, shard), (&mut log, start));
        picked.inspect_err(|e| {
            writeln!(log, "the selection failed, so the gate fails: {e}").ok();
        })
    });
    let log = path.strip_prefix(&cx.root).unwrap_or(&path);
    let log = log.to_string_lossy().into_owned();
    let ended = |outcome| {
        let mut report = GateReport::unrun(&planned.gate, outcome);
        report.took = start.elapsed().into();
        report.log = log;
        report
    };
    match picked {
        Ok(p) if p.files.is_empty() => {
            let mut report = ended(Outcome::Skipped(Skip::EmptyShard));
            report.note = Some(p.note);
            report.selection = Some(p.selected);
            Err(Box::new(report))
        }
        Ok(p) => Ok(Some(p)),
        Err(_) => Err(Box::new(ended(Outcome::Failed(Failure::Exit(1))))),
    }
}

pub(crate) fn reported(
    picked: Option<&Picked>,
    mut report: GateReport,
    root: &Path,
) -> Result<GateReport> {
    if let Some(p) = picked {
        report.selection = Some(p.selected.clone());
        report.files = vitest::times(root, &p.report)?;
    }
    Ok(report)
}
