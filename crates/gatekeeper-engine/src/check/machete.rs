use crate::ratchet::reports;
use crate::run::CheckCx as Cx;
use crate::{Result, arch, fs, graph, runner};
use gatekeeper_model::Glob;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

pub(crate) fn workspace(cx: &Cx) -> (PathBuf, String) {
    let dir = Path::new(&cx.config.rust.manifest)
        .parent()
        .unwrap_or(Path::new(""));
    (cx.root.join(dir), dir.to_string_lossy().into_owned())
}

fn ignored(dir: &Path, member: &str, excused: &[Glob]) -> Result<Vec<String>> {
    let manifest = fs::join(if member == "." { "" } else { member }, "Cargo.toml");
    let table = fs::toml(&dir.join(&manifest))?;
    let lists = ["package", "workspace"].iter();
    let lists = lists.map(|k| table.pointer(&format!("/{k}/metadata/cargo-machete/ignored")));
    let names = lists.flat_map(fs::strings);
    let names = names.filter(|n| !arch::any(excused, n));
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
    let out = cx
        .programs
        .capture(&bin.to_string_lossy(), &args, (&dir, &[]))?;
    let mut found = reports::machete(&runner::stdout(&out));
    if out.status.code() != Some(0) && (found.is_empty() || out.status.code() != Some(1)) {
        return Err(runner::failed("cargo-machete", &out));
    }
    let members = graph::cargo::read(&dir)?.into_iter().map(|m| m.root);
    let members: BTreeSet<String> = members.chain([".".into()]).collect();
    for m in &members {
        found.extend(ignored(&dir, m, &cx.config.rust.machete_ignored.0)?);
    }
    Ok(found.into_iter().map(|f| fs::join(&prefix, &f)).collect())
}
