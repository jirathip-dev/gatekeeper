use crate::health::count;
use crate::repo::Files;
use crate::run::CheckCx as Cx;
use crate::text::ext;
use crate::{Result, arch, fs, packs};
use serde::Deserialize;
use std::collections::BTreeMap;

#[derive(Deserialize)]
struct Lang {
    ext: Vec<String>,
    hits: Vec<String>,
}

#[derive(Deserialize)]
struct Patterns {
    lang: Vec<Lang>,
}

fn file_hits(path: &str, text: &str, side: count::Side, hits: &[String]) -> Vec<String> {
    let mut seen: BTreeMap<&str, usize> = BTreeMap::new();
    let tested = count::tagged(side, text).filter_map(|(test, line)| test.then_some(line));
    for line in tested {
        for hit in hits {
            *seen.entry(hit).or_default() += line.matches(hit.as_str()).count();
        }
    }
    let each = seen
        .into_iter()
        .flat_map(|(hit, n)| (1..=n).map(move |i| (hit, i)));
    each.map(|(hit, i)| format!("{path}: {hit} #{i}")).collect()
}

/// Sleeps and wall-clock reads in test lines, by the patterns in the core pack's `test-sleeps.toml`; `[tests] soak` files are exempt.
pub fn run(cx: &Cx) -> Result<Vec<String>> {
    let patterns: Patterns = packs::data("core/files/test-sleeps.toml", "test-sleeps patterns")?;
    let mut out = Vec::new();
    for path in cx.repo.files(Files::Tracked)? {
        let mut langs = patterns.lang.iter();
        if !arch::any(&cx.config.tests.soak, &path)
            && let Some(lang) = langs.find(|l| l.ext.iter().any(|e| e == ext(&path)))
            && let Some(side) = count::side(&path, &cx.config.tests)
        {
            let text = fs::text(&cx.root.join(&path));
            out.extend(file_hits(&path, &text, side, &lang.hits));
        }
    }
    Ok(out)
}
