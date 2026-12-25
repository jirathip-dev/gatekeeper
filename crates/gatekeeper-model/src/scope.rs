use crate::{Change, Gate, Glob, Platform, Toolchain, number};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::num::NonZeroU32;

/// `[scope]`: the workspace graphs to read, and the files outside every project that widen nothing.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScopeConfig {
    pub graphs: BTreeSet<GraphKind>,
    #[serde(default)]
    pub ignore: Vec<Glob>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum GraphKind {
    Pnpm,
    Cargo,
    SwiftPm,
}

/// `[legs.<name>]`: an extra CI job; `after` names the one leg it waits for and whose kept files it receives.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Leg {
    pub platform: Platform,
    #[serde(default)]
    pub setup: BTreeSet<Toolchain>,
    #[serde(default)]
    pub after: Option<String>,
}

/// The workspace's projects by root folder (`.` the repo root), each with the roots it needs.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(transparent)]
pub struct Graph {
    pub projects: BTreeMap<String, BTreeSet<String>>,
}

impl Graph {
    /// The project holding `file`: the deepest root it lies under.
    #[must_use]
    pub fn owner(&self, file: &str) -> Option<&String> {
        self.projects
            .keys()
            .filter(|root| root.as_str() == "." || file.starts_with(&format!("{root}/")))
            .max_by_key(|root| if root.as_str() == "." { 0 } else { root.len() })
    }

    /// Where `file` lies; `widens` says whether one outside every project reaches them all.
    #[must_use]
    pub fn place(&self, file: &str, widens: impl Fn(&str) -> bool) -> Place<&String> {
        let config = file.starts_with(".gatekeeper/");
        match self.owner(file).filter(|_| !config) {
            Some(root) => Place::In(root),
            None if widens(file) => Place::Shared,
            None if config => Place::Config,
            None => Place::Ignored,
        }
    }

    /// `roots` and every project they need, directly or through another.
    #[must_use]
    pub fn reach(&self, roots: &[String]) -> BTreeSet<String> {
        let mut reach = BTreeSet::new();
        for root in roots {
            let (all, needs) = (self.projects.keys(), |p, q| self.needs(p, q));
            walk(root, &all, &needs, &mut |p| reach.insert(p.clone()));
        }
        reach
    }

    /// # Errors
    pub fn affected<'a, F>(
        &'a self,
        files: impl IntoIterator<Item = (F, Place<&'a String>)>,
    ) -> Result<BTreeSet<String>, F> {
        let mut hit = BTreeSet::new();
        let (all, users) = (self.projects.keys(), |p, q| self.needs(q, p));
        spread(files, &all, &users, &mut |p| hit.insert(p.clone()))?;
        Ok(hit)
    }

    fn needs(&self, project: &String, other: &String) -> bool {
        let needs = self.projects.get(project);
        needs.is_some_and(|needs| needs.contains(other))
    }
}

/// Where a changed file lies, for a gate's scope and its cache key alike; `Config` is under `.gatekeeper/` and in `[scope] ignore`: it widens nothing, and every key still covers it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place<P> {
    In(P),
    Shared,
    Config,
    Ignored,
}

impl<P> Place<P> {
    /// Whether the record of a gate whose projects reach what `reach` names covers a file here.
    #[must_use]
    pub fn read_by(self, reach: impl Fn(P) -> bool) -> bool {
        match self {
            Place::In(root) => reach(root),
            Place::Shared | Place::Config => true,
            Place::Ignored => false,
        }
    }
}

fn spread<P: Copy, F>(
    files: impl IntoIterator<Item = (F, Place<P>)>,
    all: &(impl Iterator<Item = P> + Clone),
    linked: &impl Fn(P, P) -> bool,
    new: &mut impl FnMut(P) -> bool,
) -> Result<(), F> {
    for (file, place) in files {
        match place {
            Place::In(root) => walk(root, all, linked, new),
            Place::Shared => return Err(file),
            Place::Config | Place::Ignored => {}
        }
    }
    Ok(())
}

fn walk<P: Copy>(
    at: P,
    all: &(impl Iterator<Item = P> + Clone),
    linked: &impl Fn(P, P) -> bool,
    new: &mut impl FnMut(P) -> bool,
) {
    if new(at) {
        for next in all.clone() {
            if linked(at, next) {
                walk(next, all, linked, new);
            }
        }
    }
}

/// The graph and `[scope] ignore` a plan was cut with: what a `projects` gate's record reads.
#[derive(Clone, Debug, Default)]
pub struct Workspace {
    pub graph: Graph,
    pub ignore: Vec<Glob>,
}

impl Workspace {
    /// Whether `gate`'s result over a project set reads `file`: a file of one it reaches, or one outside every project that widens it.
    #[must_use]
    pub fn reads(&self, gate: &Gate, reach: &BTreeSet<String>, file: &str) -> bool {
        let place = self.graph.place(file, |f| gate.widens(f, &self.ignore));
        place.read_by(|root| reach.contains(root))
    }
}

/// What a run diffs against: the files a change touched, or everything and why.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Trigger {
    Change(BTreeSet<Change>),
    Everything(Widened),
}

impl Default for Trigger {
    fn default() -> Trigger {
        Trigger::Everything(Widened::Forced)
    }
}

/// The projects a change can reach, or every project and why.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Affected {
    All(Widened),
    Projects(BTreeSet<String>),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Widened {
    NotAPullRequest,
    Forced,
    NoBase,
    OutsideEveryProject(String),
}

impl fmt::Display for Widened {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Widened::NotAPullRequest => f.write_str("not a change"),
            Widened::Forced => f.write_str("--all or scope full"),
            Widened::NoBase => f.write_str("no base to diff"),
            Widened::OutsideEveryProject(file) => write!(f, "`{file}` is outside every project"),
        }
    }
}

impl fmt::Display for Affected {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Affected::Projects(p) => {
                let list: Vec<&str> = p.iter().map(String::as_str).collect();
                write!(f, "{} affected projects: {}", p.len(), list.join(" "))
            }
            Affected::All(why) => write!(f, "every project: {why}"),
        }
    }
}

/// `shards = N`: the jobs a gate splits into, on a lane and in CI alike.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "ShardsFile", into = "u32")]
pub struct Shards(pub NonZeroU32);

impl Default for Shards {
    fn default() -> Shards {
        Shards(NonZeroU32::MIN)
    }
}

impl From<Shards> for u32 {
    fn from(s: Shards) -> u32 {
        s.0.get()
    }
}

#[derive(Deserialize)]
#[serde(untagged)]
enum ShardsFile {
    Count(u32),
    Retired(serde::de::IgnoredAny),
}

impl TryFrom<ShardsFile> for Shards {
    type Error = &'static str;

    fn try_from(file: ShardsFile) -> Result<Shards, &'static str> {
        match file {
            ShardsFile::Count(n) => NonZeroU32::new(n)
                .map(Shards)
                .ok_or("`shards` is a count of 1 or more"),
            ShardsFile::Retired(_) => Err(
                "retired key: `shards = { hosted = N, self-hosted = M }` is one count now: `shards = N`",
            ),
        }
    }
}

/// `i/n`: one of a job's `n` shards.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Shard {
    pub index: NonZeroU32,
    pub of: NonZeroU32,
}

impl Shard {
    pub const ONE: Shard = Shard {
        index: NonZeroU32::MIN,
        of: NonZeroU32::MIN,
    };
}

impl TryFrom<String> for Shard {
    type Error = String;

    fn try_from(s: String) -> Result<Shard, String> {
        s.split_once('/')
            .and_then(|(i, n)| Some((number(i)?, number(n)?)))
            .filter(|(index, of)| index <= of)
            .map(|(index, of)| Shard { index, of })
            .ok_or_else(|| format!("`{s}` is not a shard (i/n, 1 <= i <= n)"))
    }
}

impl From<Shard> for String {
    fn from(s: Shard) -> String {
        s.to_string()
    }
}

impl fmt::Display for Shard {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}/{}", self.index, self.of)
    }
}

#[cfg(kani)]
#[path = "../tests/proofs/scope.rs"]
mod proofs;

#[cfg(test)]
mod tests;
