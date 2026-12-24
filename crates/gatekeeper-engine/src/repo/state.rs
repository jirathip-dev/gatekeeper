use super::{Commit, rename};
use crate::fetch::sha256_hex;
use crate::{Error, Result};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

#[derive(Clone, PartialEq, Eq)]
pub(super) struct Blob {
    pub mode: &'static str,
    pub bytes: Arc<[u8]>,
}

pub(super) type Tree = Arc<BTreeMap<String, Blob>>;

#[derive(Clone)]
pub(super) struct Made {
    pub commit: Commit,
    pub tree: Tree,
    pub at: usize,
}

#[derive(Clone)]
pub(super) struct State {
    pub commits: BTreeMap<String, Made>,
    pub refs: BTreeMap<String, String>,
    pub head: String,
    pub index: Tree,
}

pub(super) const HEADS: &str = "refs/heads/";

pub(super) fn sha(parts: &[&[u8]]) -> String {
    let mut id = sha256_hex(&parts.join(&0));
    id.truncate(40);
    id
}

fn letter(old: Option<&Blob>, new: Option<&Blob>) -> Option<&'static str> {
    match (old, new) {
        (None, Some(_)) => Some("A"),
        (Some(_), None) => Some("D"),
        (old, new) => (old != new).then_some("M"),
    }
}

pub(super) fn differing(old: &Tree, new: &Tree) -> Vec<(String, String)> {
    let paths: BTreeSet<&String> = old.keys().chain(new.keys()).collect();
    let each = paths.into_iter().filter_map(|p| {
        let letter = letter(old.get(p), new.get(p))?;
        Some((letter.to_owned(), p.clone()))
    });
    each.collect()
}

impl State {
    pub(super) fn tip(&self) -> Option<&Made> {
        let sha = self.refs.get(&self.head).unwrap_or(&self.head);
        self.commits.get(sha)
    }

    fn find(&self, rev: &str) -> Option<&Made> {
        if let Some(cut) = rev.rfind(['~', '^']) {
            let (from, back) = rev.split_at_checked(cut)?;
            let first = back.starts_with('^') && matches!(back, "^" | "^1");
            let steps = if first {
                1
            } else {
                back.strip_prefix('~')?.parse().ok()?
            };
            let mut at = self.find(from)?;
            for _ in 0..steps {
                at = self.commits.get(at.commit.parents.first()?)?;
            }
            return Some(at);
        }
        if rev == "HEAD" {
            return self.tip();
        }
        let names = ["", "refs/", "refs/tags/", HEADS, "refs/remotes/"];
        let held = names
            .iter()
            .find_map(|n| self.refs.get(&format!("{n}{rev}")));
        if let Some(sha) = held {
            return self.commits.get(sha);
        }
        let short = rev.len() >= 4;
        let mut each = self.commits.iter().filter(|(sha, _)| sha.starts_with(rev));
        let (Some((_, one)), None) = (each.next(), each.next()) else {
            return None;
        };
        short.then_some(one)
    }

    pub(super) fn at(&self, rev: &str) -> Result<&Made> {
        let made = self.find(rev);
        made.ok_or_else(|| Error(format!("bad revision '{rev}'")))
    }

    pub(super) fn history(&self, tip: &Made) -> BTreeSet<String> {
        let mut seen = BTreeSet::new();
        let mut left = vec![tip.commit.sha.clone()];
        while let Some(sha) = left.pop() {
            if let Some(made) = self.commits.get(&sha)
                && seen.insert(sha)
            {
                left.extend(made.commit.parents.iter().cloned());
            }
        }
        seen
    }

    pub(super) fn since(&self, base: &str) -> Result<Vec<&Made>> {
        let old = self.history(self.at(base)?);
        let new = self.history(self.at("HEAD")?);
        let mut made: Vec<&Made> = new
            .difference(&old)
            .filter_map(|s| self.commits.get(s))
            .collect();
        made.sort_by_key(|m| std::cmp::Reverse(m.at));
        Ok(made)
    }
}

pub(super) fn moved(old: &Tree, new: &Tree) -> BTreeMap<String, String> {
    let changed = differing(old, new);
    let side = |letter: &str, tree: &Tree| {
        let paths = changed.iter().filter(|(l, _)| l == letter);
        let texts = paths.filter_map(|(_, p)| Some((p.clone(), Arc::clone(&tree.get(p)?.bytes))));
        texts.collect::<Vec<_>>()
    };
    let (gone, made) = (side("D", old), side("A", new));
    let pairs = rename::pairs(
        &gone
            .iter()
            .map(|(p, b)| (p.as_str(), &**b))
            .collect::<Vec<_>>(),
        &made
            .iter()
            .map(|(p, b)| (p.as_str(), &**b))
            .collect::<Vec<_>>(),
    );
    let pairs = pairs.into_iter();
    pairs
        .map(|(to, from)| (to.to_owned(), from.to_owned()))
        .collect()
}
