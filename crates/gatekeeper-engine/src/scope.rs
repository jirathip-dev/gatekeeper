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
    let places = files
        .iter()
        .map(|c| (&c.path, graph.place(&c.path, &widens)));
    match graph.affected(places) {
        Ok(hit) => Affected::Projects(hit),
        Err(file) => Affected::All(Widened::OutsideEveryProject(file.clone())),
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
        "-z",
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
        let files = files.trim_start_matches(['\0', '\n']).split('\0');
        for file in files.filter(|f| !f.is_empty()) {
            out.push((file.to_owned(), sha.to_owned(), body.to_owned()));
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests;
