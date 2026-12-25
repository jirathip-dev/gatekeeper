use super::machete::workspace;
use crate::fs::{self, join as at};
use crate::ratchet::pubs::{self, Member};
use crate::run::CheckCx as Cx;
use crate::{Error, Result, graph};
use serde_json::Value;
use std::path::Path;

fn published(manifest: &Value, root: &Value) -> bool {
    let inherit = manifest.pointer("/package/publish/workspace") == Some(&Value::Bool(true));
    let publish = if inherit {
        root.pointer("/workspace/package/publish")
    } else {
        manifest.pointer("/package/publish")
    };
    match publish {
        Some(Value::Bool(b)) => *b,
        Some(Value::Array(a)) => !a.is_empty(),
        _ => true,
    }
}

fn below(root: &Path, dir: &Path) -> Result<String> {
    let real = |p: &Path| p.canonicalize().map_err(|e| Error::at(p, e));
    let (top, real) = (real(root)?, real(dir)?);
    let inside = real.strip_prefix(top);
    let inside = inside.map_err(|_| Error::at(dir, "[rust] manifest is outside the repo"))?;
    Ok(inside.to_string_lossy().into_owned())
}

/// The `pub` scan over the workspace members' files: a `pub` value no other crate names, an item only tests name, a type nothing names.
pub fn run(cx: &Cx) -> Result<Vec<String>> {
    let (dir, prefix) = workspace(cx);
    let root = fs::toml(&dir.join("Cargo.toml"))?;
    let (mut members, mut exempt) = (Vec::new(), Vec::new());
    for n in graph::cargo::read(&dir)? {
        let own = if n.root == "." { "" } else { &n.root };
        let manifest = fs::toml(&dir.join(at(own, "Cargo.toml")))?;
        let published = published(&manifest, &root);
        if published {
            exempt.push(n.name);
        }
        let dir = Some(at(&prefix, own)).filter(|d| !d.is_empty());
        let dir = dir.unwrap_or_else(|| ".".into());
        members.push(Member { dir, published });
    }
    let listed = cx.repo.inside(&below(cx.root, &dir)?)?;
    let files = listed.iter().filter(|p| fs::has_ext(Path::new(p), "rs"));
    let files = files.filter_map(|p| Some((at(&prefix, p), fs::read(&dir.join(p)).ok()?)));
    let files: Vec<(String, String)> = files.collect();
    if files.is_empty() && !members.is_empty() {
        let none = "git lists no .rs file under this workspace, so the pub scan read nothing";
        return Err(Error::at(&dir, none));
    }
    if !exempt.is_empty() {
        cx.say(format!("published, so exempt: {}", exempt.join(", ")));
    }
    let exported = &cx.config.rust.exported.0;
    let stray = exported
        .iter()
        .filter(|g| !files.iter().any(|(p, _)| g.matches(p)))
        .map(|g| format!("[rust.exported] `{g}` matches no file"));
    let mut found: Vec<String> = stray.collect();
    found.extend(pubs::scan(&members, &files, exported));
    Ok(found)
}
