mod diff;
mod git;
mod ignore;
mod memory;
mod rename;
mod split;
mod state;

pub use git::Git;
pub use memory::Memory;

use crate::Result;
use crate::text::within;
use std::path::Path;
use std::sync::Arc;

/// Which of a checkout's files a question is about; an ignored file is in none but `Tracked`.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Files {
    Tracked,
    Untracked,
    Both,
}

/// What the base is compared with.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Head,
    Worktree,
}

/// A commit: its sha, its parents' and its whole message.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Commit {
    pub sha: String,
    pub parents: Vec<String>,
    pub body: String,
}

impl Commit {
    pub(crate) fn subject(&self) -> String {
        let lines = self.body.lines().map(str::trim_end);
        let lines = lines.skip_while(|l| l.is_empty());
        let lines: Vec<&str> = lines.take_while(|l| !l.is_empty()).collect();
        lines.join(" ")
    }

    pub(crate) fn merge(&self) -> bool {
        self.parents.len() > 1
    }
}

/// What a check asks of the repo it runs on, each path from the repo's root: [`Git`] in a run, [`Memory`] in a case.
#[expect(clippy::missing_errors_doc, reason = "each error is git's own words")]
pub trait Repo: Send + Sync {
    fn is_top(&self) -> bool;
    fn files(&self, which: Files) -> Result<Vec<String>>;
    fn inside(&self, dir: &str) -> Result<Vec<String>> {
        let files = self.files(Files::Both)?;
        let files = files.iter().filter_map(|p| within(dir, p));
        Ok(files.map(str::to_owned).collect())
    }
    fn entries(&self) -> Result<Vec<(String, String)>>;
    fn status(&self) -> Result<Vec<(String, String)>>;
    fn clean_head(&self) -> Option<String>;
    fn head(&self) -> Result<String>;
    fn branch(&self) -> Option<String>;
    fn merge_base(&self, revs: &[&str]) -> Result<String>;
    fn changes(&self, base: &str, side: Side, under: &str) -> Result<Vec<(String, String)>>;
    fn diff(&self, base: &str, renames: bool) -> Result<String>;
    fn blob(&self, rev: &str, path: &str) -> Result<Option<String>>;
    fn show(&self, rev: &str, path: &str) -> Option<String>;
    fn dir(&self, rev: &str, dir: &str) -> Result<Vec<String>>;
    fn commit(&self, rev: &str) -> Option<Commit>;
    fn log(&self, base: &str) -> Result<Vec<Commit>>;
    fn added(&self, base: &str, dir: &str) -> Result<Vec<(String, String, String)>>;
    fn ignored(&self, path: &str) -> bool;
}

/// A repo a case can fill: what `git init`, `add`, `commit`, `update-ref` and `checkout -B` do.
#[expect(clippy::missing_errors_doc, reason = "each error is git's own words")]
pub trait Checkout: Repo {
    fn init(&self, branch: &str) -> Result<()>;
    fn add(&self, dir: &str) -> Result<()>;
    fn save(&self, message: &str, amend: bool) -> Result<String>;
    fn point(&self, name: &str, rev: Option<&str>) -> Result<()>;
    fn switch(&self, branch: &str) -> Result<()>;
    fn copied(&self, to: &Path) -> Arc<dyn Checkout>;
}

#[cfg(test)]
mod tests;
