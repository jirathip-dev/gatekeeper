use super::scope::Doc;
use super::text::Text;
use crate::arch::any;
use crate::run::CheckCx as Cx;
use crate::{Result, runner};
use gatekeeper_model::{Glob, Names, Prefix, SetName, Source};
use std::collections::{BTreeMap, BTreeSet};

pub(crate) struct Sets<'a>(Vec<(&'a SetName, &'a [Prefix], BTreeSet<String>)>);

fn list(cx: &Cx, source: &Source, listed: &[Glob]) -> Result<(Option<String>, Vec<String>)> {
    match source {
        Source::File(f) => {
            let unlisted = !any(listed, f);
            let bad = unlisted.then(|| format!("names: `{f}` is not listed as generated"));
            Ok(match std::fs::read_to_string(cx.root.join(f)) {
                Ok(t) => (Some(t), bad.into_iter().collect()),
                Err(e) => (None, vec![format!("names: `{f}`: {e}")]),
            })
        }
        Source::Run(cmd) => {
            let out = cx.programs.sh(cmd, cx.root)?;
            if out.status.success() {
                return Ok((Some(runner::stdout(&out)), vec![]));
            }
            let code = out.status.code().unwrap_or(-1);
            let err = runner::stderr(&out);
            let end = runner::last_line(&err).unwrap_or_default();
            Ok((None, vec![format!("names: `{cmd}` exited {code}: {end}")]))
        }
    }
}

type Found = BTreeMap<SetName, BTreeMap<String, Option<String>>>;

pub(crate) fn every(
    cx: &Cx,
    names: &Names,
    listed: &[Glob],
) -> Result<(Option<Found>, Vec<String>)> {
    let (text, mut bad) = match list(cx, &names.source, listed)? {
        (Some(t), bad) => (t, bad),
        (None, bad) => return Ok((None, bad)),
    };
    let mut found = Found::new();
    for (n, l) in text.lines().enumerate().filter(|(_, l)| !l.is_empty()) {
        let mut f = l.splitn(3, '\t');
        let set = f.next().map(|s| SetName::try_from(s.to_owned()));
        match (set, f.next()) {
            (Some(Ok(set)), Some(name)) if !name.is_empty() && !name.contains('`') => {
                let about = f.next().map(str::to_owned);
                found.entry(set).or_default().insert(name.to_owned(), about);
            }
            _ => bad.push(format!(
                "names: line {} is not <set> TAB <name> [TAB <description>]",
                n + 1
            )),
        }
    }
    Ok((Some(found), bad))
}

pub(crate) fn read<'a>(
    cx: &Cx,
    names: Option<&'a Names>,
    listed: &[Glob],
) -> Result<(Sets<'a>, Vec<String>)> {
    let Some(names) = names else {
        return Ok((Sets(vec![]), vec![]));
    };
    let (found, mut bad) = every(cx, names, listed)?;
    let Some(mut found) = found else {
        return Ok((Sets(vec![]), bad));
    };
    for (set, held) in &found {
        bad.extend(undescribed(set, held));
    }
    let mut sets = vec![];
    for (set, prefixes) in &names.sets {
        let held: BTreeSet<String> = found.remove(set).unwrap_or_default().into_keys().collect();
        if held.is_empty() {
            bad.push(format!("names: set `{set}` has no name"));
        }
        sets.push((set, prefixes.as_slice(), held));
    }
    Ok((Sets(sets), bad))
}

fn undescribed(set: &SetName, held: &BTreeMap<String, Option<String>>) -> Vec<String> {
    if held.values().all(Option::is_none) {
        return vec![];
    }
    let mut first = BTreeMap::<&str, &str>::new();
    let mut bad = vec![];
    for (name, about) in held {
        match about.as_deref() {
            None => bad.push(format!("names: {set} `{name}` has no description")),
            Some(a) => match first.get(a) {
                Some(twin) => bad.push(format!(
                    "names: {set} `{name}` has the description of `{twin}`"
                )),
                None => {
                    first.insert(a, name);
                }
            },
        }
    }
    bad
}

pub(crate) fn unknown(sets: &Sets, skip: &[Glob], doc: &Doc, text: &Text) -> Vec<String> {
    let mut bad = vec![];
    for s in text.spans.iter().filter(|s| !any(skip, s)) {
        let claims = sets.0.iter().flat_map(|(set, prefixes, held)| {
            prefixes
                .iter()
                .filter_map(move |p| p.claim(s).map(|w| (set, w, held)))
        });
        let claims: Vec<_> = claims.collect();
        if claims.iter().any(|(_, w, held)| held.contains(*w)) {
            continue;
        }
        if let Some((set, w, _)) = claims.first() {
            bad.push(format!("{}: `{s}`: no {set} `{w}`", doc.path));
        }
    }
    bad
}

#[cfg(test)]
mod tests;
