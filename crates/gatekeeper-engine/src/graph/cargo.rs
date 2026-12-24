use super::{Named, members};
use crate::{Error, Result, fs};
use gatekeeper_model::Glob;
use serde_json::Value;
use std::path::Path;

pub(crate) const KINDS: [&str; 3] = ["dependencies", "dev-dependencies", "build-dependencies"];

fn globs(top: &Value, key: &str) -> Result<Vec<Glob>> {
    fs::strings(top.pointer(&format!("/workspace/{key}")))
        .map(|s| {
            Glob::try_from(s.to_owned())
                .map_err(|e| Error(format!("Cargo.toml: workspace.{key}: {e}")))
        })
        .collect()
}

pub(crate) fn name(manifest: &Value) -> Option<&str> {
    manifest.pointer("/package/name")?.as_str()
}

pub(crate) fn read(root: &Path) -> Result<Vec<Named>> {
    let top = fs::toml(&root.join("Cargo.toml"))?;
    let (include, except) = (globs(&top, "members")?, globs(&top, "exclude")?);
    let mut dirs = members(root, &include, &except, "Cargo.toml");
    if top.get("package").is_some() {
        dirs.push(".".to_owned());
    }
    dirs.iter()
        .map(|dir| {
            let path = root.join(dir).join("Cargo.toml");
            let manifest = fs::toml(&path)?;
            let name = name(&manifest).ok_or_else(|| Error::at(&path, "no package.name"))?;
            Ok(Named::of(name, dir, &manifest, &KINDS))
        })
        .collect()
}

pub(crate) fn package_args(root: &Path, projects: &[String]) -> Result<Vec<String>> {
    let mut args = Vec::new();
    let manifests = projects.iter().map(|d| root.join(d).join("Cargo.toml"));
    for path in manifests.filter(|p| p.is_file()) {
        if let Some(name) = name(&fs::toml(&path)?) {
            args.extend(["-p".to_owned(), name.to_owned()]);
        }
    }
    if args.is_empty() {
        args.push("--workspace".to_owned());
    }
    Ok(args)
}
