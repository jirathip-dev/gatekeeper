use crate::arch::{config, frozen};
use crate::docs::scope::{self, Class};
use crate::docs::{names, paths, text, watch};
use crate::run::CheckCx as Cx;
use crate::{Error, Result};

/// Docs name real paths, links and names, agent text is listed as generated, and a watched key changes with a doc line.
pub fn run(cx: &Cx) -> Result<Vec<String>> {
    let listed = config::generated(cx.root)?;
    let docs = scope::docs(cx.root, &cx.config.docs);
    let (sets, mut bad) = names::read(cx, cx.config.docs.names.as_ref(), &listed)?;
    bad.extend(scope::unmatched(&cx.config.docs, &docs));
    bad.extend(scope::unlisted(&docs, &listed));
    for doc in &docs {
        let text = text::read(cx.root, doc)?;
        if doc.class != Class::Record {
            bad.extend(paths::stale(cx, doc, &text));
            bad.extend(names::unknown(&sets, &cx.config.docs.skip, doc, &text));
        }
        bad.extend(paths::broken_links(cx.root, doc, &text));
    }
    let body = cx
        .pr_body
        .map(|b| std::fs::read_to_string(cx.root.join(b)))
        .transpose();
    let body = body.map_err(|e| Error(format!("the PR body: {e}")))?;
    let base = cx.base;
    let head = cx.facts.head_ref.as_deref().unwrap_or_default();
    let skips = &cx.config.docs.watch_skip_heads;
    let skip = skips.iter().find(|g| !head.is_empty() && g.matches(head));
    let watched = skip.is_none() && body.is_some_and(|b| !b.contains("no doc:"));
    if let Some(base) = base.filter(|_| watched) {
        let diff = frozen::diff(cx.repo, base)?;
        bad.extend(watch::undocumented(&cx.config.docs, &docs, &diff));
    }
    let skipped = skip.filter(|_| base.is_some()).map(|g| {
        format!("; watched-key check skipped: head `{head}` matches watch_skip_heads `{g}`")
    });
    cx.say(format!(
        "docs: {} files, {} findings{}",
        docs.len(),
        bad.len(),
        skipped.unwrap_or_default()
    ));
    Ok(bad)
}

#[cfg(test)]
mod tests;
