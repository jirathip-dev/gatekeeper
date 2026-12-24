use super::config::{self, PATH};
use super::scan;
use crate::baseline::{Written, save};
use crate::{Error, Result, fs};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

#[derive(Default)]
pub(crate) struct Listed {
    pub sizes: BTreeMap<String, usize>,
    pub crossings: BTreeSet<String>,
}

fn parse(text: &str) -> Listed {
    let lines = text.lines().map(str::trim);
    let crossings = lines.clone().filter(|l| l.contains(" -> "));
    let sizes = lines.filter_map(|l| {
        let (k, n) = l.rsplit_once(' ')?;
        Some((k.to_owned(), n.parse().ok()?))
    });
    Listed {
        sizes: sizes.collect(),
        crossings: crossings.map(str::to_owned).collect(),
    }
}

pub(crate) fn read(root: &Path, file: &str) -> Listed {
    parse(&fs::text(&root.join(file)))
}

/// `baseline core/arch`: the size offenders and layer crossings of today; once written, only shrinks.
pub fn write(root: &Path) -> Result<Written> {
    let a = config::load(root)?.ok_or_else(|| Error(format!("no {PATH}: no arch baseline")))?;
    let path = root.join(a.baseline());
    let now = scan::scan(root, &a, &Listed::default());
    let old = fs::read(&path).ok().map(|text| parse(&text));
    let (mut kept, mut unlisted) = (vec![], vec![]);
    for (k, n) in now.sizes {
        let was = old.as_ref().map_or(Some(n), |o| o.sizes.get(&k).copied());
        kept.extend(was.map(|was| format!("{k} {}", n.min(was))));
        if was.is_none_or(|was| n > was) {
            unlisted.push(format!("{k} {n}"));
        }
    }
    let (listed, new): (Vec<String>, Vec<String>) = (now.crossed.into_iter())
        .partition(|k| old.as_ref().is_none_or(|o| o.crossings.contains(k)));
    kept.extend(listed);
    unlisted.extend(new);
    let lines = save(&path, kept.into_iter())?;
    Ok(Written {
        path,
        lines,
        unlisted,
        note: None,
    })
}

#[cfg(test)]
mod tests;
