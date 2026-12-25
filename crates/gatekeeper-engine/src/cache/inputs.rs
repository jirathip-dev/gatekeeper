use crate::fetch::sha256_hex;
use crate::repo::Repo;
use crate::{Error, Result};
use gatekeeper_model::{Gate, Workspace};
use std::collections::BTreeMap;
use std::path::Path;

/// The worktree's files as a run starts: git's blob for a clean tracked file, the bytes' sha256 for a changed one.
#[derive(Default)]
pub struct Inputs {
    files: BTreeMap<String, String>,
    pub commit: Option<String>,
}

/// # Errors
pub fn read(root: &Path, repo: &dyn Repo) -> Result<Inputs> {
    let mut files: BTreeMap<String, String> = repo.entries()?.into_iter().collect();
    let status = repo.status()?;
    for (_, path) in status.iter().filter(|(xy, _)| !xy.ends_with(' ')) {
        match std::fs::read(root.join(path)) {
            Ok(bytes) => files.insert(path.clone(), format!("file {}", sha256_hex(&bytes))),
            Err(_) => files.remove(path),
        };
    }
    let commit = repo.head().ok().filter(|_| status.is_empty());
    Ok(Inputs { files, commit })
}

fn is_source(path: &str) -> bool {
    let in_crate = path.strip_prefix("crates/").and_then(|p| p.split_once('/'));
    path.starts_with("packs/")
        || matches!(path, "Cargo.toml" | "Cargo.lock")
        || in_crate.is_some_and(|(_, p)| p == "Cargo.toml" || p.starts_with("src/"))
}

impl Inputs {
    /// # Errors
    pub fn source(&self, root: &Path) -> Result<String> {
        let mut all = String::new();
        for path in self.files.keys().filter(|p| is_source(p)) {
            let at = root.join(path);
            let bytes = std::fs::read(&at).map_err(|e| Error::at(&at, e))?;
            all.extend([&sha256_hex(&bytes), " ", path, "\n"]);
        }
        Ok(sha256_hex(all.as_bytes()))
    }

    /// How many files a gate reads over `projects` and the sha256 of their sorted `id path` lines.
    #[must_use]
    pub fn of(&self, gate: &Gate, projects: &[String], ws: &Workspace) -> (usize, String) {
        let reach = ws.graph.reach(projects);
        let reads = |path: &str| {
            if gate.projects.is_empty() {
                gate.reads(path)
            } else {
                ws.reads(gate, &reach, path)
            }
        };
        let read = self.files.iter().filter(|(path, _)| reads(path));
        let lines: Vec<String> = read.map(|(path, id)| format!("{id} {path}\n")).collect();
        (lines.len(), sha256_hex(lines.concat().as_bytes()))
    }
}

#[cfg(test)]
mod tests;
