use crate::baseline::Written;
use crate::docs::names;
use crate::ratchet::folder;
use crate::repo::Files;
use crate::run::CheckCx as Cx;
use crate::{Error, Result, arch, fs};
use gatekeeper_model::{CountName, Counted, SURFACE_STEP, SetName};

const NONE: &str = "no [surface]: nothing is counted";

fn counted(set: &SetName, n: usize, unit: &'static str) -> Counted {
    Counted {
        name: CountName::surface(set),
        n: u32::try_from(n).unwrap_or(u32::MAX),
        step: SURFACE_STEP,
        unit,
        gate: "core/surface",
    }
}

pub(crate) fn measure(cx: &Cx) -> Result<(Vec<Counted>, Vec<String>)> {
    let config = cx.config;
    let surface = &config.surface;
    let (mut counts, mut out) = (Vec::new(), Vec::new());
    if let (false, Some(list)) = (surface.names.is_empty(), &config.docs.names) {
        let listed = arch::config::generated(cx.root)?;
        let (found, bad) = names::every(cx, list, &listed)?;
        let found = found.ok_or_else(|| Error(bad.join("; ")))?;
        for set in &surface.names {
            match found.get(set) {
                Some(held) => counts.push(counted(set, held.len(), "names")),
                None => out.push(format!(
                    "surface-{set}: the names list prints no `{set}` name: print the set or drop it from [surface] names"
                )),
            }
        }
    }
    if !surface.lines.is_empty() {
        let files = cx.repo.files(Files::Tracked)?;
        for (set, globs) in &surface.lines {
            let read = files.iter().filter(|f| arch::any(globs, f));
            let texts = read.map(|f| fs::text(&cx.root.join(f)));
            let n = texts.map(|t| t.lines().filter(|l| !l.trim().is_empty()).count());
            counts.push(counted(set, n.sum(), "lines"));
        }
    }
    Ok((counts, out))
}

/// Each `[surface]` count, a set's names in the docs gate's names list or a glob list's non-blank lines, under the lowest ceiling in `ci/ratchet/surface-<count>.d`.
pub fn run(cx: &Cx) -> Result<Vec<String>> {
    let (counts, mut out) = measure(cx)?;
    if counts.is_empty() && out.is_empty() {
        cx.say(NONE);
        return Ok(out);
    }
    let (found, notes) = folder::held(cx.root, &counts)?;
    out.extend(found);
    cx.say(notes.join(", "));
    Ok(out)
}

/// # Errors
pub fn baseline(cx: &Cx) -> Result<Written> {
    let (counts, _) = measure(cx)?;
    folder::ceilings(cx.root, cx.facts.today, &counts, NONE)
}
