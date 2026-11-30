use crate::arch::{config, frozen};
use crate::docs::scope::{self, Class};
use crate::docs::{generated, names, paths, text, watch};
use crate::run::CheckCx as Cx;
use crate::{Error, Result};
use std::fs;

/// Docs name real paths, links and names, agent text is listed as generated, and a watched key changes with a doc line.
pub fn run(cx: &Cx) -> Result<Vec<String>> {
    let listed = config::generated(cx.root)?;
    let docs = scope::docs(cx.root, &cx.config.docs);
    let (sets, mut bad) = names::read(cx.root, cx.config.docs.names.as_ref(), &listed)?;
    bad.extend(scope::unmatched(&cx.config.docs, &docs));
    bad.extend(generated::unlisted(&docs, &listed));
    for doc in &docs {
        let text = text::read(cx.root, doc)?;
        if doc.class != Class::Record {
            bad.extend(paths::stale(cx.root, &cx.config.docs.skip, doc, &text));
            bad.extend(names::unknown(&sets, &cx.config.docs.skip, doc, &text));
        }
        bad.extend(paths::broken_links(cx.root, doc, &text));
    }
    let body = cx.pr_body.map(fs::read_to_string).transpose();
    let body = body.map_err(|e| Error(format!("the PR body: {e}")))?;
    let watched = cx
        .base
        .filter(|_| body.is_some_and(|b| !b.contains("no doc:")));
    let skip = cx.facts.head_ref.as_deref().and_then(|head| {
        let glob = cx
            .config
            .docs
            .watch_skip_heads
            .iter()
            .find(|g| g.matches(head));
        glob.map(|g| {
            format!("; watched-key check skipped: head `{head}` matches watch_skip_heads `{g}`")
        })
    });
    if let (Some(base), None) = (watched, &skip) {
        bad.extend(watch::undocumented(
            &cx.config.docs,
            &docs,
            &frozen::diff(cx.root, base)?,
        ));
    }
    let skipped = skip.filter(|_| cx.base.is_some()).unwrap_or_default();
    cx.note
        .set(format!(
            "docs: {} files, {} findings{skipped}",
            docs.len(),
            bad.len()
        ))
        .ok();
    Ok(bad)
}
