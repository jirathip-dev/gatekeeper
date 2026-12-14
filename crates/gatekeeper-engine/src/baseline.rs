use crate::run::{self, CheckCx, RunCtx};
use crate::{Error, Result, check};
use gatekeeper_model::{Gate, GateId, Step};
use std::cell::OnceCell;
use std::collections::BTreeSet;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

#[must_use]
pub fn path(root: &Path, id: &GateId) -> PathBuf {
    root.join(".gatekeeper/baseline")
        .join(format!("{}.txt", id.file_stem()))
}

fn lines(text: &str) -> impl Iterator<Item = String> + '_ {
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(str::to_owned)
}

pub(crate) fn findings(name: &str, cx: &CheckCx) -> Vec<String> {
    let found = check::run(name, cx).unwrap_or_else(|e| vec![e.0]);
    found.iter().flat_map(|f| lines(f)).collect()
}

fn read(path: &Path) -> Result<Option<BTreeSet<String>>> {
    match fs::read_to_string(path) {
        Ok(text) => Ok(Some(lines(&text).collect())),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(Error::at(path, e)),
    }
}

pub(crate) struct Baseline {
    listed: BTreeSet<String>,
    met: BTreeSet<String>,
}

impl Baseline {
    pub(crate) fn load(root: &Path, id: &GateId) -> Result<Baseline> {
        Ok(Baseline {
            listed: read(&path(root, id))?.unwrap_or_default(),
            met: BTreeSet::new(),
        })
    }

    pub(crate) fn unlisted(&mut self, findings: Vec<String>) -> Vec<String> {
        let new = findings
            .iter()
            .filter(|f| !self.listed.contains(*f))
            .cloned()
            .collect();
        self.met.extend(findings);
        new
    }

    pub(crate) fn listed(&self) -> impl Iterator<Item = &String> {
        self.listed.iter()
    }

    pub(crate) fn stale<'a>(&'a self, projects: &'a [String]) -> impl Iterator<Item = &'a String> {
        let ran = |l: &&String| {
            projects.is_empty() || projects.iter().any(|p| l.starts_with(&format!("{p}/")))
        };
        self.listed.difference(&self.met).filter(ran)
    }
}

/// What `baseline <gate>` left: the file, its lines, and the new findings it would not add.
pub struct Written {
    pub path: PathBuf,
    pub lines: usize,
    pub unlisted: Vec<String>,
    /// What a writer says instead of the count of its lines.
    pub note: Option<String>,
}

fn check_steps(gate: &Gate) -> Vec<&String> {
    let checks = gate.steps.iter().filter_map(|s| match s {
        Step::Check { check } => Some(check),
        _ => None,
    });
    checks.collect()
}

fn now(checks: Vec<&String>, cx: &RunCtx, scratch: &Path) -> BTreeSet<String> {
    let each = checks.into_iter().flat_map(|name| {
        let dir = scratch.join(name);
        findings(name, &cx.check(&dir, &OnceCell::new(), &[]))
    });
    each.collect()
}

/// # Errors
pub fn write(gate: &Gate, cx: &RunCtx) -> Result<Written> {
    let checks = check_steps(gate);
    let scratch = run::out_dir(&cx.root).join("check");
    if let [name] = checks[..]
        && let Some(written) =
            check::baseline(name, &cx.check(&scratch.join(name), &OnceCell::new(), &[]))
    {
        return written;
    }
    let now = match &gate.timed {
        Some(timed) => crate::health::timed::slow(gate, timed, cx)?,
        None if checks.is_empty() => {
            return Err(Error(format!(
                "{}: no check step, so no findings to list",
                gate.id
            )));
        }
        None => now(checks, cx, &scratch),
    };
    shrink(&cx.root, &gate.id, now)
}

pub(crate) fn shrink(root: &Path, id: &GateId, now: BTreeSet<String>) -> Result<Written> {
    let path = path(root, id);
    let (keep, unlisted): (BTreeSet<String>, Vec<String>) = match read(&path)? {
        None => (now, Vec::new()),
        Some(old) => (
            old.intersection(&now).cloned().collect(),
            now.difference(&old).cloned().collect(),
        ),
    };
    if keep.is_empty() {
        if path.exists() {
            fs::remove_file(&path).map_err(|e| Error::at(&path, e))?;
        }
    } else {
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir).map_err(|e| Error::at(dir, e))?;
        }
        let text = keep.iter().fold(String::new(), |t, l| t + l + "\n");
        fs::write(&path, text).map_err(|e| Error::at(&path, e))?;
    }
    Ok(Written {
        path,
        lines: keep.len(),
        unlisted,
        note: None,
    })
}
