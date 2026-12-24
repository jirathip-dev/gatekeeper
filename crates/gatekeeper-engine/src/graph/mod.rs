pub(crate) mod cargo;
pub(crate) mod pnpm;
mod swiftpm;

use crate::arch::any;
use crate::{Result, fs};
use gatekeeper_model::{Glob, Graph, GraphKind};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::fs::DirEntry;
use std::path::Path;

const SKIPPED: [&str; 2] = ["node_modules", "target"];

pub(crate) struct Named {
    pub(crate) name: String,
    pub(crate) root: String,
    needs: BTreeSet<String>,
}

impl Named {
    fn of(name: &str, root: &str, manifest: &Value, kinds: &[&str]) -> Named {
        let tables = kinds.iter().filter_map(|k| manifest.get(*k)?.as_object());
        let needs = tables.flatten().map(|(key, dep)| {
            let renamed = dep.get("package").and_then(Value::as_str);
            renamed.unwrap_or(key).to_owned()
        });
        Named {
            name: name.to_owned(),
            root: root.to_owned(),
            needs: needs.collect(),
        }
    }
}

fn by_name(found: &[Named]) -> Vec<(String, BTreeSet<String>)> {
    let roots: BTreeMap<&str, &String> = found.iter().map(|n| (n.name.as_str(), &n.root)).collect();
    let needs = |n: &Named| {
        let needs = n.needs.iter().filter_map(|d| roots.get(d.as_str()));
        let needs = needs.filter(|r| **r != &n.root);
        needs.map(|r| (*r).clone()).collect()
    };
    found.iter().map(|n| (n.root.clone(), needs(n))).collect()
}

fn members(root: &Path, globs: &[Glob], except: &[Glob], manifest: &str) -> Vec<String> {
    let keep = |e: &DirEntry, _: &str| {
        let name = e.file_name();
        let hidden = name.to_string_lossy().starts_with('.') || SKIPPED.iter().any(|s| name == *s);
        name == manifest || fs::is_dir(e) && !hidden
    };
    let mut found = BTreeSet::new();
    for glob in globs {
        let top = glob.dir();
        for path in fs::walk(root, &top, &keep) {
            let Some((dir, _)) = path.rsplit_once('/') else {
                continue;
            };
            if dir != top && glob.matches(dir) && !any(except, dir) {
                found.insert(dir.to_owned());
            }
        }
    }
    found.into_iter().collect()
}

/// # Errors
pub fn read(root: &Path, kinds: &BTreeSet<GraphKind>) -> Result<Graph> {
    let mut graph = Graph::default();
    for kind in kinds {
        let found = match kind {
            GraphKind::Cargo => by_name(&cargo::read(root)?),
            GraphKind::Pnpm => by_name(&pnpm::read(root)?),
            GraphKind::SwiftPm => swiftpm::read(root)?,
        };
        for (project, needs) in found {
            graph.projects.entry(project).or_default().extend(needs);
        }
    }
    Ok(graph)
}
