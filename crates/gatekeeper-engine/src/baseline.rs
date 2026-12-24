use crate::run::{self, CheckCx, RunCtx};
use crate::{Error, Result, check, fs};
use gatekeeper_model::{Gate, GateId, Step};
use std::cell::OnceCell;
use std::collections::BTreeSet;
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
    let run = check::RUN.iter().find(|(n, _)| *n == name);
    let found = run.map_or_else(
        || Err(Error(format!("no built-in check `{name}`"))),
        |(_, run)| run(cx),
    );
    let found = found.unwrap_or_else(|e| vec![e.0]);
    found.iter().flat_map(|f| lines(f)).collect()
}

fn read(path: &Path) -> Result<Option<BTreeSet<String>>> {
    Ok(fs::read_opt(path)?.map(|text| lines(&text).collect()))
}

pub(crate) fn save(path: &Path, lines: impl Iterator<Item = String>) -> Result<usize> {
    let text: String = lines.map(|l| l + "\n").collect();
    if text.is_empty() {
        fs::remove_file(path)?;
    } else {
        fs::write(path, &text)?;
    }
    Ok(text.lines().count())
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

impl Written {
    pub(crate) fn note(path: PathBuf, note: impl Into<String>) -> Written {
        Written {
            note: Some(note.into()),
            ..Written::listed(path, 0, Vec::new())
        }
    }

    pub(crate) fn listed(path: PathBuf, lines: usize, unlisted: Vec<String>) -> Written {
        Written {
            path,
            lines,
            unlisted,
            note: None,
        }
    }

    pub(crate) fn join(root: &Path, at: &str, mut each: Vec<Written>, none: &str) -> Written {
        if each.len() == 1 {
            return each.remove(0);
        }
        let notes = each.iter().map(|w| {
            let path = w.path.strip_prefix(root).unwrap_or(&w.path).display();
            format!("{path}: {}", w.note.as_deref().unwrap_or_default())
        });
        let mut notes = notes.collect::<Vec<String>>().join("; ");
        if notes.is_empty() {
            none.clone_into(&mut notes);
        }
        Written {
            lines: each.iter().map(|w| w.lines).sum(),
            unlisted: each.into_iter().flat_map(|w| w.unlisted).collect(),
            ..Written::note(root.join(at), notes)
        }
    }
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
        && let Some((_, write)) = check::BASELINE.iter().find(|(n, _)| n == name)
    {
        return write(&cx.check(&scratch.join(name), &OnceCell::new(), &[]));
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
    let lines = save(&path, keep.into_iter())?;
    Ok(Written::listed(path, lines, unlisted))
}

#[cfg(test)]
mod tests;
