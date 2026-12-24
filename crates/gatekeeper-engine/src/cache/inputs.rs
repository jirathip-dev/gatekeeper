use crate::Result;
use crate::fetch::sha256_hex;
use crate::repo::Repo;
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

impl Inputs {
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
