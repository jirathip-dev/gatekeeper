use super::{Named, members};
use crate::{Error, Result, fs};
use gatekeeper_model::Glob;
use serde_json::Value;
use std::path::Path;

pub(crate) const KINDS: [&str; 4] = [
    "dependencies",
    "devDependencies",
    "peerDependencies",
    "optionalDependencies",
];

fn patterns(text: &str) -> Vec<String> {
    let mut listing = false;
    let mut out = Vec::new();
    for line in text.lines() {
        let item = line.trim();
        if item.is_empty() || item.starts_with('#') {
            continue;
        }
        if !line.starts_with([' ', '\t', '-']) {
            listing = item.starts_with("packages:");
        } else if let Some(item) = item.strip_prefix('-').filter(|_| listing) {
            out.push(item.trim().trim_matches(['\'', '"']).to_owned());
        }
    }
    out
}

pub(super) fn read(root: &Path) -> Result<Vec<Named>> {
    let path = root.join("pnpm-workspace.yaml");
    let text = fs::read(&path)?;
    let (mut include, mut except) = (Vec::new(), Vec::new());
    for pattern in patterns(&text) {
        let (list, pattern) = match pattern.strip_prefix('!') {
            Some(p) => (&mut except, p),
            None => (&mut include, pattern.as_str()),
        };
        let glob = Glob::try_from(pattern.trim_start_matches("./").to_owned());
        list.push(glob.map_err(|e| Error::at(&path, e))?);
    }
    let dirs = members(root, &include, &except, "package.json");
    dirs.iter()
        .map(|dir| {
            let json: Value = fs::json(&root.join(dir).join("package.json"))?;
            let name = json.get("name").and_then(Value::as_str).unwrap_or(dir);
            Ok(Named::of(name, dir, &json, &KINDS))
        })
        .collect()
}
