use crate::{Result, runner};
use gatekeeper_model::{Affected, Change, ChangeKind, Graph, Trigger, Widened};
use std::collections::BTreeSet;
use std::path::Path;

/// The projects a change can reach: those holding a changed file, then every project that needs one of them.
#[must_use]
pub fn affected(graph: &Graph, trigger: &Trigger, widens: impl Fn(&str) -> bool) -> Affected {
    let files = match trigger {
        Trigger::Everything(why) => return Affected::All(why.clone()),
        Trigger::Change(files) => files,
    };
    let mut hit = BTreeSet::new();
    for file in files.iter().map(|c| &c.path) {
        match graph.owner(file) {
            Some(root) => {
                hit.insert(root.clone());
            }
            None if widens(file) => {
                return Affected::All(Widened::OutsideEveryProject(file.clone()));
            }
            None => {}
        }
    }
    loop {
        let before = hit.len();
        for (root, needs) in &graph.projects {
            if !needs.is_disjoint(&hit) {
                hit.insert(root.clone());
            }
        }
        if hit.len() == before {
            return Affected::Projects(hit);
        }
    }
}

/// # Errors
pub fn changed(root: &Path, base: &str) -> Result<BTreeSet<Change>> {
    let diff = runner::changes(root, &[base])?;
    let new = runner::listed(root, &["--others", "--exclude-standard"])?;
    let diffed = diff.into_iter().map(|(status, path)| {
        let kind = match &*status {
            "A" => ChangeKind::Added,
            "D" => ChangeKind::Deleted,
            _ => ChangeKind::Modified,
        };
        Change { path, kind }
    });
    let kind = ChangeKind::Added;
    let added = new.into_iter().map(|path| Change { path, kind });
    Ok(diffed.chain(added).collect())
}

/// # Errors
pub fn added_by(root: &Path, base: &str, dir: &str) -> Result<Vec<(String, String, String)>> {
    let range = format!("{base}..HEAD");
    let args = [
        "log",
        "--no-merges",
        "--diff-filter=A",
        "--name-only",
        "--format=%x1e%h%x1f%B%x1f",
        &range,
        "--",
        dir,
    ];
    let log = runner::git(root, &args)?;
    let mut out = Vec::new();
    for commit in log.split('\x1e').skip(1) {
        let parts: Vec<&str> = commit.splitn(3, '\x1f').collect();
        let [sha, body, files] = parts[..] else {
            continue;
        };
        for file in files.lines().filter(|l| !l.is_empty()) {
            out.push((file.to_owned(), sha.to_owned(), body.to_owned()));
        }
    }
    Ok(out)
}
