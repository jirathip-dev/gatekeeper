use super::any;
use super::frozen::Change;
use super::pattern::Pattern;
use super::scan::SLASHES;
use crate::{Error, Result};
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

pub(crate) struct Found {
    pub gate: Vec<String>,
    pub shadow: Vec<String>,
}

type Rule<'a> = (&'a Seam, Pattern);

fn source(f: &str) -> bool {
    let ext = Path::new(f)
        .extension()
        .and_then(|x| x.to_str())
        .unwrap_or_default();
    ["rs", "ts", "tsx"].contains(&ext) || SLASHES.contains(&ext)
}

fn rules<'a>(seams: &'a [Seam], files: &[String]) -> Result<Vec<Rule<'a>>> {
    seams
        .iter()
        .map(|s| {
            let p = Pattern::new(&s.pattern, s.ignore_case).map_err(|e| {
                Error(format!(
                    "seam `{}`: bad pattern `{}`: {e}",
                    s.name, s.pattern
                ))
            })?;
            let none = |g: &&Glob| !files.iter().any(|f| g.matches(f));
            if let Some(g) = s.owner.iter().find(none) {
                return Err(Error(format!(
                    "seam `{}`: owner `{g}` matches no file",
                    s.name
                )));
            }
            Ok((s, p))
        })
        .collect()
}

fn judged<'r, 'a>(rules: &'r [Rule<'a>], f: &str) -> Vec<&'r Rule<'a>> {
    let on = |s: &Seam| {
        if s.paths.is_empty() {
            source(f)
        } else {
            any(&s.paths, f)
        }
    };
    rules
        .iter()
        .filter(|(s, _)| on(s) && !any(&s.owner, f))
        .collect()
}

fn line(on: &[&Rule], (f, n, t): (&str, usize, &str), out: &mut Found) {
    if source(f) && t.trim_start().starts_with("//") {
        return;
    }
    for (s, _) in on.iter().filter(|(_, p)| p.hits(t)) {
        let owner = if s.owner.is_empty() {
            "no module".to_owned()
        } else {
            let names: Vec<String> = s.owner.iter().map(ToString::to_string).collect();
            names.join(", ")
        };
        let why = s
            .why
            .as_deref()
            .map_or_else(String::new, |w| format!(": {w}"));
        let found = format!("seam {}: {f}:{n}: use {owner}{why}", s.name);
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
    let rules = rules(seams, files)?;
    let mut out = Found {
        gate: vec![],
        shadow: vec![],
    };
    if let Some(diff) = added {
        for c in diff.iter().filter(|c| c.added) {
            line(
                &judged(&rules, &c.file),
                (&c.file, c.line, &c.text),
                &mut out,
            );
        }
        return Ok(out);
    }
    for f in files {
        let on = judged(&rules, f);
        if on.is_empty() {
            continue;
        }
        let src = std::fs::read_to_string(root.join(f)).unwrap_or_default();
        for (i, t) in src.lines().enumerate() {
            line(&on, (f, i + 1, t), &mut out);
        }
    }
    Ok(out)
}
