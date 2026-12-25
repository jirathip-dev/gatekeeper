use crate::Result;
use crate::repo::{Files, Repo, Side};
use gatekeeper_model::{Affected, Change, ChangeKind, Graph, Trigger, Widened};
use std::collections::BTreeSet;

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
pub fn changed(repo: &dyn Repo, base: &str) -> Result<BTreeSet<Change>> {
    let diff = repo.changes(base, Side::Worktree, "")?;
    let new = repo.files(Files::Untracked)?;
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

#[cfg(test)]
mod tests;
