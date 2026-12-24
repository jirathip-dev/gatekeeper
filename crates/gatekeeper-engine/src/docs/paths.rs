use super::scope::Doc;
use super::text::Text;
use crate::arch::any;
use crate::fs;
use crate::run::CheckCx as Cx;
use std::path::{Path, PathBuf};

fn dir(root: &Path, doc: &Doc) -> PathBuf {
    root.join(Path::new(&doc.path).parent().unwrap_or(Path::new("")))
}

pub(crate) fn broken_links(root: &Path, doc: &Doc, text: &Text) -> Vec<String> {
    let dir = dir(root, doc);
    let gone = text.links.iter().filter(|t| !dir.join(t).exists());
    gone.map(|t| format!("{}: link `{t}` does not exist", doc.path))
        .collect()
}

pub(crate) fn stale(cx: &Cx, doc: &Doc, text: &Text) -> Vec<String> {
    let (root, skip) = (cx.root, &cx.config.docs.skip);
    let dir = dir(root, doc);
    let up = Path::new(&doc.path).parent().unwrap_or(Path::new(""));
    let mut bad = vec![];
    for s in text.spans.iter().filter(|s| !any(skip, s)) {
        let (from, at) = if s.starts_with("../") {
            (&*dir, up)
        } else {
            (root, Path::new(""))
        };
        let ignored = |path: &str| cx.repo.ignored(&at.join(path).to_string_lossy());
        bad.extend(missing_path(s, from, ignored).map(|g| format!("{}: `{s}`: {g}", doc.path)));
    }
    bad
}

fn missing_path(s: &str, root: &Path, ignored: impl Fn(&str) -> bool) -> Option<String> {
    let p = s.trim_start_matches("./");
    let odd = |c: char| c.is_whitespace() || "*<>{}…$~#?|()[]'\",@=".contains(c);
    if p.contains(odd) || p.contains("::") || p.contains("://") {
        return None;
    }
    let (path, line) = match p.rsplit_once(':') {
        Some((a, n)) => (a, Some(n.split('-').next()?.parse::<usize>().ok()?)),
        None => (p, None),
    };
    let first = path.split('/').next().unwrap_or_default();
    if !(path.contains('/') || line.is_some()) || first.is_empty() || !root.join(first).exists() {
        return None;
    }
    let path = path.trim_end_matches('/');
    let f = root.join(path);
    if !f.exists() {
        return (!ignored(path)).then(|| "no such path".into());
    }
    let n = line?;
    let short = fs::text(&f).lines().count() < n;
    short.then(|| format!("{path} has fewer than {n} lines"))
}

#[cfg(test)]
mod tests;
