use crate::config::read_toml;
use crate::ratchet::reports;
use crate::run::CheckCx as Cx;
use crate::{Error, Result, graph, runner};
use gatekeeper_model::Glob;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

pub(crate) fn workspace(cx: &Cx) -> (PathBuf, String) {
    let dir = Path::new(&cx.config.rust.manifest)
        .parent()
        .unwrap_or(Path::new(""));
    (cx.root.join(dir), dir.to_string_lossy().into_owned())
}

pub(crate) fn at(prefix: &str, rel: &str) -> String {
    if prefix.is_empty() {
        rel.to_owned()
    } else {
        format!("{prefix}/{rel}")
    }
}

fn ignored(dir: &Path, member: &str, excused: &[Glob]) -> Result<Vec<String>> {
    let manifest = at(if member == "." { "" } else { member }, "Cargo.toml");
    let table = read_toml(&dir.join(&manifest))?;
    let lists = ["package", "workspace"].into_iter().filter_map(|k| {
        let machete = table.get(k)?.get("metadata")?.get("cargo-machete")?;
        machete.get("ignored")?.as_array()
    });
    let names = lists.flatten().filter_map(toml::Value::as_str);
    let names = names.filter(|n| !excused.iter().any(|g| g.matches(n)));
    Ok(names
        .map(|n| format!("{manifest}: ignored for cargo-machete: {n}"))
        .collect())
}

/// Pinned cargo-machete with `--with-metadata`; each unused dependency, and each name in a manifest's machete `ignored` list that `[rust.machete-ignored]` does not excuse, is a finding.
pub fn run(cx: &Cx) -> Result<Vec<String>> {
    let (dir, prefix) = workspace(cx);
    let inside = format!("{prefix}/");
    let cargo = (cx.projects.iter()).filter(|p| cx.root.join(p).join("Cargo.toml").is_file());
    let dirs: Vec<&str> = cargo
        .map(|p| p.strip_prefix(&inside).unwrap_or(p))
        .collect();
    if dirs.is_empty() && !cx.projects.is_empty() {
        return Ok(Vec::new());
    }
    let bin = cx.tool("cargo-machete")?;
    let mut args = vec!["--with-metadata"];
    args.extend(dirs);
    let out = runner::capture(&bin.to_string_lossy(), &args, &dir)?;
    let mut found = reports::machete(&String::from_utf8_lossy(&out.stdout));
    if out.status.code() != Some(0) && (found.is_empty() || out.status.code() != Some(1)) {
        return Err(Error(format!(
            "cargo-machete exited {}: {}",
            out.status,
            String::from_utf8_lossy(&out.stderr).trim()
        )));
    }
    let mut members: BTreeSet<String> = graph::cargo::read(&dir)?
        .into_iter()
        .map(|m| m.root)
        .collect();
    members.insert(".".into());
    for m in &members {
        found.extend(ignored(&dir, m, &cx.config.rust.machete_ignored.0)?);
    }
    Ok(found.into_iter().map(|f| at(&prefix, &f)).collect())
}
