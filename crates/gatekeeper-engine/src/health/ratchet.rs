use crate::Result;
use crate::baseline::Written;
use crate::ratchet::{folder, trailer};
use gatekeeper_model::{Ceiling, Date, Lines, number};
use serde_json::Value;
use std::cmp::Reverse;
use std::collections::BTreeMap;
use std::fmt;
use std::ops::Bound::{Excluded, Unbounded};
use std::path::Path;

pub(crate) const DIR: &str = "ci/tests/ratio.d";
pub(crate) const LOWER: &str = "./.gatekeeper/run baseline core/test-health";
const RECORD: &str = "test-health";

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Held {
    raise: Reverse<u32>,
    pub(crate) ceiling: Ceiling,
}

impl fmt::Display for Held {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.ceiling.fmt(f)
    }
}

fn parse(file: &Value) -> std::result::Result<Held, String> {
    let raise = file
        .get("raise")
        .map_or(Some(0), |v| number(&v.to_string()));
    let raise = raise.ok_or("`raise` is no count of the owner's raises: 1, then 2")?;
    Ok(Held {
        raise: Reverse(raise),
        ceiling: folder::ceiling(file)?,
    })
}

pub(crate) fn read(root: &Path) -> Result<Vec<(String, Held)>> {
    folder::read_as(root, DIR, parse)
}

fn line(old: Ceiling, new: Ceiling) -> String {
    format!("`Ratchet: {RECORD} {old} → {new} (#issue, q<N>)`")
}

fn refused(at: Held, base: Held) -> String {
    let (Reverse(n), old, new) = (base.raise, base.ceiling, at.ceiling);
    if at.raise > base.raise {
        return format!(
            "the base's ceiling {old} has `raise = {n}`, so a file under an older raise does not count: write it again ({LOWER})"
        );
    }
    let only = format!("ceiling {new} is not under the base's ceiling {old}: a ceiling only falls");
    if new == old {
        return only;
    }
    let next = n.saturating_add(1);
    let how = line(old, new);
    format!(
        "{only}; a raise the owner approved has `raise = {next}` in this file and a commit that carries {how}"
    )
}

fn raises(files: &[(String, Held)], base: Held, bodies: &str) -> Vec<(String, String)> {
    let mut each: BTreeMap<u32, Vec<&(String, Held)>> = BTreeMap::new();
    for file in files {
        each.entry(file.1.raise.0).or_default().push(file);
    }
    let approved = trailer::find_as(bodies, "Ratchet", |s| s.parse::<Ceiling>().ok());
    let above = each.range((Excluded(base.raise.0), Unbounded));
    let judged = above.filter_map(|(n, now)| {
        let (path, new) = now.iter().max_by_key(|(_, h)| h.ceiling)?;
        let before = each.get(&(n - 1));
        let Some((_, old)) = before.and_then(|b| b.iter().min_by_key(|(_, h)| h.ceiling)) else {
            let why = format!("`raise = {n}` follows no `raise = {}`", n - 1);
            return Some((path.clone(), why));
        };
        let (old, new) = (old.ceiling, new.ceiling);
        let own = |t: &trailer::Trailer<Ceiling>| {
            t.record.as_deref() == Some(RECORD) && (t.old, t.new) == (old, new)
        };
        let why = format!(
            "a raise is the owner's decision: no commit carries {}",
            line(old, new)
        );
        (!approved.iter().any(own)).then(|| (path.clone(), why))
    });
    judged.collect()
}

pub(crate) fn broken(
    files: &[(String, Held)],
    changes: &[(String, String)],
    bodies: &str,
) -> Vec<(String, String)> {
    let added = |p: &String| changes.iter().any(|(status, a)| status == "A" && a == p);
    let old = files.iter().filter(|(p, _)| !added(p)).map(|(_, h)| *h);
    let base = old.min();
    let mut out = folder::broken(files, changes, &format!(" ({LOWER})"));
    let Some(base) = base else {
        return out;
    };
    for (path, why) in &mut out {
        if let Some((_, at)) = files.iter().find(|(p, _)| p == path && added(p)) {
            *why = refused(*at, base);
        }
    }
    out.extend(raises(files, base, bodies));
    out
}

pub(crate) fn write(root: &Path, today: Date, lines: Lines) -> Result<Written> {
    let files = read(root)?;
    let raise = folder::lowest(&files).map_or(Reverse(0), |(_, h)| h.raise);
    let ceiling = Ceiling::fits(lines);
    let (stem, text) = (
        format!("{today}-{}", ceiling.hundredths()),
        format!("ceiling = {ceiling}\n"),
    );
    let (stem, text) = match raise {
        Reverse(0) => (stem, text),
        Reverse(n) => (format!("{stem}-raise-{n}"), format!("{text}raise = {n}\n")),
    };
    let fits = Held { raise, ceiling };
    folder::add(root, (DIR, "the ratio"), &files, (fits, stem, text))
}

#[cfg(test)]
mod tests;
