pub(crate) mod count;
pub(crate) mod coverage;
pub(crate) mod entry;
pub mod flaky;
pub mod judge;
pub mod junit;
pub(crate) mod place;
pub(crate) mod ratchet;
pub mod rerun;
pub mod spans;
pub(crate) mod timed;

use crate::baseline::Baseline;
use crate::fs;
use crate::run::{RunCtx, Vars, held, said};
use gatekeeper_model::{Failure, Gate, Lines, Sighting, Tenths, TestsConfig};
use std::cell::OnceCell;
use std::fs::File;
use std::io::Write as _;
use std::path::Path;

pub(crate) fn coverage(
    gate: &Gate,
    cx: &RunCtx,
    log: &mut File,
    (note, covered): (&OnceCell<String>, &mut Option<Tenths>),
) -> Result<(), Failure> {
    let Some(cov) = &gate.coverage else {
        return Ok(());
    };
    let judged = coverage::judge(&gate.id, cov, cx);
    let judged = judged.map_err(|e| said(log, e, Failure::Exit(1)))?;
    *covered = Some(judged.lines);
    for line in [&judged.note].into_iter().chain(&judged.findings) {
        writeln!(log, "{line}").ok();
    }
    note.set(judged.note).ok();
    held(judged.findings.is_empty())
}

pub(crate) fn totals<'a>(
    root: &Path,
    files: impl Iterator<Item = &'a str>,
    tests: &TestsConfig,
) -> Lines {
    let counted = files.filter_map(|p| Some((p, count::counted(p, tests)?)));
    let each = counted.map(|(p, side)| count::lines(side, &fs::text(&root.join(p))));
    each.fold(Lines::default(), |sum, l| sum + l)
}

pub(crate) type Out<'a> = (
    &'a mut File,
    &'a mut Baseline,
    &'a OnceCell<String>,
    &'a OnceCell<Vec<Sighting>>,
);

pub(crate) fn turn(gate: &Gate, cx: &RunCtx) -> crate::Result<Option<File>> {
    gate.timed.as_ref().map(|_| timed::turn(cx)).transpose()
}

pub(crate) fn before(
    gate: &Gate,
    (cx, vars): (&RunCtx, &Vars),
    log: &mut File,
) -> Result<Option<place::Place>, Failure> {
    let cleared = gate.timed.as_ref().map(|t| place::clear(cx, t, vars));
    let cleared = cleared.transpose();
    cleared.map_err(|e| said(log, e, Failure::Exit(1)))
}

pub(crate) fn after(
    (steps, cleared): (Result<(), Failure>, Option<&place::Place>),
    at: &timed::Run,
    out: Out,
) -> Result<(), Failure> {
    match (at.gate.timed.as_ref().zip(cleared), steps) {
        (Some(timed), steps @ (Ok(()) | Err(Failure::Exit(_)))) => {
            timed::run(timed, steps, at, out)
        }
        (_, steps) => steps,
    }
}
