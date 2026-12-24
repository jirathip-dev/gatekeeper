use super::any;
use super::frozen::Change;
use super::pattern::Pattern;
use super::scan::source;
use crate::text::is_comment;
use crate::{Error, Result, fs, refuse};
use gatekeeper_model::Glob;
use serde::Deserialize;
use std::path::Path;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Seam {
    name: String,
    pattern: String,
    owner: Vec<Glob>,
    #[serde(default)]
    paths: Vec<Glob>,
    why: Option<String>,
    #[serde(default)]
    ignore_case: bool,
    #[serde(default)]
    shadow: bool,
}

impl Seam {
    fn judges(&self, f: &str) -> bool {
        let on = any(&self.paths, f) || self.paths.is_empty() && source(f);
        on && !any(&self.owner, f)
    }

    fn found(&self, at: &str) -> String {
        let owners: Vec<String> = self.owner.iter().map(ToString::to_string).collect();
        let owner = if owners.is_empty() {
            "no module".to_owned()
        } else {
            owners.join(", ")
        };
        let why = self.why.as_ref().map(|w| format!(": {w}"));
        let why = why.unwrap_or_default();
        format!("seam {}: {at}: use {owner}{why}", self.name)
    }
}

#[derive(Default)]
pub(crate) struct Found {
    pub gate: Vec<String>,
    pub shadow: Vec<String>,
}

type Rule<'a> = (&'a Seam, Pattern);

fn rule<'a>(s: &'a Seam, files: &[String]) -> Result<Rule<'a>> {
    let (name, pattern) = (&s.name, &s.pattern);
    let p = Pattern::new(pattern, s.ignore_case);
    let p = p.map_err(|e| Error(format!("seam `{name}`: bad pattern `{pattern}`: {e}")))?;
    let unmatched = |g: &&Glob| !files.iter().any(|f| g.matches(f));
    let unmatched = s.owner.iter().find(unmatched);
    refuse(unmatched, |g| {
        format!("seam `{name}`: owner `{g}` matches no file")
    })?;
    Ok((s, p))
}

fn line(on: &[&Rule], (f, n, t): (&str, usize, &str), out: &mut Found) {
    if is_comment(t) && source(f) {
        return;
    }
    for (s, _) in on.iter().filter(|(_, p)| p.hits(t)) {
        let found = s.found(&format!("{f}:{n}"));
        if s.shadow {
            out.shadow.push(format!("shadow {found}"));
        } else {
            out.gate.push(found);
        }
    }
}

pub(crate) fn findings(
    root: &Path,
    seams: &[Seam],
    files: &[String],
    added: Option<&[Change]>,
) -> Result<Found> {
    let rules: Vec<Rule> = seams
        .iter()
        .map(|s| rule(s, files))
        .collect::<Result<_>>()?;
    let judged = |f: &str| -> Vec<&Rule> { rules.iter().filter(|(s, _)| s.judges(f)).collect() };
    let mut out = Found::default();
    if let Some(diff) = added {
        for c in diff.iter().filter(|c| c.added) {
            line(&judged(&c.file), (&c.file, c.line, &c.text), &mut out);
        }
        return Ok(out);
    }
    for f in files {
        let on = judged(f);
        if on.is_empty() {
            continue;
        }
        let src = fs::text(&root.join(f));
        for (t, n) in src.lines().zip(1..) {
            line(&on, (f, n, t), &mut out);
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests;
