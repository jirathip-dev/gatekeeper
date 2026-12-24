use super::config::{Arch, PATH};
use super::{any, walk};
use crate::run::CheckCx as Cx;
use crate::{Error, Result, runner};
use gatekeeper_model::Glob;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

pub(crate) fn unsized_shared(a: &Arch) -> Vec<String> {
    let covered = |g: &Glob| {
        let g = g.to_string();
        let probe = g.replace("**", "x/y").replace('*', "x");
        let probe = if g.ends_with("/**") {
            probe + "/z.rs"
        } else {
            probe
        };
        a.size.iter().any(|s| any(&s.paths, &probe))
    };
    let why = "falls under no `[[size]]` rule: a shared file must be kept from growing";
    (a.shared.iter().filter(|g| !covered(g)))
        .map(|g| format!("{PATH}: shared `{g}` {why}"))
        .collect()
}

fn matched(root: &Path, globs: &[Glob]) -> Vec<String> {
    let named: Vec<String> = globs.iter().map(ToString::to_string).collect();
    let mut found = walk(root, &named);
    found.retain(|p| any(globs, p));
    found
}

pub(crate) fn stale(cx: &Cx, a: &Arch) -> Result<Vec<String>> {
    let root = cx.root;
    let Some(cmd) = a.generate.as_deref().filter(|_| !a.generated.is_empty()) else {
        return Ok(vec![]);
    };
    let (globs, files): (Vec<Glob>, Vec<Glob>) = a
        .generated
        .iter()
        .cloned()
        .partition(|g| g.to_string().contains('*'));
    let read = |p: &str| fs::read(root.join(p)).ok();
    let found = matched(root, &globs);
    let all = files.iter().map(ToString::to_string).chain(found.clone());
    let before: BTreeMap<_, _> = all.map(|p| (p.clone(), read(&p))).collect();
    for at in found.iter().map(|p| root.join(p)) {
        fs::remove_file(&at).map_err(|e| Error::at(&at, e))?;
    }
    let ran = cx.programs.sh(cmd, root);
    let mut paths: BTreeSet<String> = before.keys().cloned().collect();
    paths.extend(matched(root, &globs));
    let mut bad = vec![];
    for p in paths {
        let (at, was) = (root.join(&p), before.get(&p).cloned().flatten());
        if read(&p) == was {
            continue;
        }
        bad.push(format!(
            "{p}: differs from what `{cmd}` writes: run it and commit the output, never hand-merge a generated file"
        ));
        match was {
            Some(b) => fs::write(&at, b),
            None => fs::remove_file(&at),
        }
        .map_err(|e| Error::at(&at, e))?;
    }
    let ran = ran?;
    if !ran.status.success() {
        let code = ran.status.code().unwrap_or(-1);
        let err = runner::stderr(&ran);
        return Ok(vec![format!("`{cmd}` exited {code}: {err}")]);
    }
    Ok(bad)
}

#[cfg(test)]
mod tests;
