pub mod inputs;
pub mod key;
mod lookup;
pub mod mode;
mod store;
pub mod versions;

pub use inputs::Inputs;
pub use mode::mode;
pub use versions::Ident;

use crate::Result;
use gatekeeper_model::{
    CacheConfig, CacheNote, Failure, GateReport, Hit, Key, KeyParts, Millis, Outcome, Planned,
    ProjectCache, Proof, Record, Refusal, Shard, Tier, Workspace,
};
use lookup::Lookup;
use std::path::{Path, PathBuf};
use store::Ran;

/// A run with the cache on: the store, the tiers `mode` gave it, and what a key and a lookup need.
pub struct Results {
    pub store: PathBuf,
    pub read: Vec<Tier>,
    pub write: Option<Tier>,
    pub config: CacheConfig,
    pub now: u64,
    pub salt: String,
    pub ident: Ident,
    pub inputs: Inputs,
}

/// Whether a gate keeps one record per project: a `projects` gate run unsharded over a graph's projects.
#[must_use]
pub fn per_project(planned: &Planned, shard: Shard) -> bool {
    !planned.projects.is_empty() && shard.of == Shard::ONE.of
}

/// The project sets a gate keeps one record each for.
#[must_use]
pub fn units(planned: &Planned, shard: Shard) -> Vec<&[String]> {
    if per_project(planned, shard) {
        planned.projects.iter().map(std::slice::from_ref).collect()
    } else {
        vec![&planned.projects[..]]
    }
}

struct Unit<'a> {
    projects: &'a [String],
    key: Key,
    parts: Box<KeyParts>,
    recheck: Option<Tier>,
    note: ProjectCache,
}

impl<'a> Unit<'a> {
    fn find(res: &Results, projects: &'a [String], (key, parts): (Key, Box<KeyParts>)) -> Unit<'a> {
        let tiers = res.read.iter();
        let found = tiers.filter_map(|t| Some((*t, store::read(&res.store, *t, &key)?.ok())));
        let (recheck, note) = match lookup::lookup(&key, &parts, found, res) {
            Lookup::Miss => (None, ProjectCache::Ran),
            Lookup::Refused(tier, why) => {
                if why == Refusal::Expired {
                    store::remove(&res.store, tier, &key);
                }
                (None, ProjectCache::Refused(why))
            }
            Lookup::Hit(Record { proof, took, .. }) => {
                (None, ProjectCache::Cached(Hit { proof, took }))
            }
            Lookup::Recheck(tier, r) => (Some(tier), ProjectCache::Rechecked(r.proof)),
        };
        Unit {
            projects,
            key,
            parts,
            recheck,
            note,
        }
    }
}

fn note(found: &[Unit], each: bool) -> Option<CacheNote> {
    let notes = || {
        let notes = found.iter().map(|u| (u.projects.concat(), u.note.clone()));
        Some(CacheNote::Projects(notes.collect()))
    };
    match found.first().map(|u| &u.note) {
        _ if each => notes(),
        Some(ProjectCache::Refused(why)) => Some(CacheNote::Refused(*why)),
        Some(ProjectCache::Rechecked(proof)) => Some(CacheNote::Rechecked(proof.clone())),
        _ => None,
    }
}

fn all_hit<'a>(notes: impl Iterator<Item = &'a ProjectCache>) -> Option<Hit> {
    let mut all: Option<Hit> = None;
    for note in notes {
        let ProjectCache::Cached(hit) = note else {
            return None;
        };
        let (proof, took) = (hit.proof.clone(), Millis(0));
        let all = all.get_or_insert(Hit { proof, took });
        all.took.0 = all.took.0.saturating_add(hit.took.0);
    }
    all
}

fn mismatch<'a>(mut notes: impl Iterator<Item = &'a ProjectCache>) -> Option<Proof> {
    notes.try_fold(None, |_, note| match note {
        ProjectCache::Rechecked(proof) => Some(Some(proof.clone())),
        _ => None,
    })?
}

pub(crate) fn gate(
    res: &Results,
    planned: &Planned,
    (shard, ws, files): (Shard, &Workspace, Option<&str>),
    root: &Path,
    run: impl FnOnce(&[String]) -> Result<GateReport>,
) -> Result<GateReport> {
    let mut found = Vec::new();
    for projects in units(planned, shard) {
        let at = (shard, projects, files);
        match key::keyed(&planned.gate, at, &res.ident, (&res.inputs, ws), root)? {
            Ok(keyed) => found.push(Unit::find(res, projects, keyed)),
            Err(why) => {
                let mut report = run(&planned.projects)?;
                report.cache = Some(CacheNote::Unkeyed(why));
                return Ok(report);
            }
        }
    }
    let cache = note(&found, per_project(planned, shard));
    if let Some(hit) = all_hit(found.iter().map(|u| &u.note)) {
        let mut report = GateReport::unrun(&planned.gate, Outcome::Cached(hit));
        report.projects.clone_from(&planned.projects);
        report.cache = cache;
        return Ok(report);
    }
    found.retain(|u| !matches!(u.note, ProjectCache::Cached(_)));
    let ran: Vec<String> = found.iter().flat_map(|u| u.projects.to_vec()).collect();
    let mut report = run(&ran)?;
    report.cache = cache;
    settle(res, report, found)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Act {
    Keep,
    Remove(Tier),
    Record(Tier),
}

fn act(outcome: &Outcome, recheck: Option<Tier>, write: Option<Tier>) -> Act {
    match (outcome, recheck, write) {
        (Outcome::Failed(_), Some(tier), _) => Act::Remove(tier),
        (Outcome::Passed { .. }, _, Some(tier)) => Act::Record(tier),
        _ => Act::Keep,
    }
}

fn settle(res: &Results, mut report: GateReport, ran: Vec<Unit>) -> Result<GateReport> {
    let took = Millis(report.took.0 / u64::try_from(ran.len()).unwrap_or(1).max(1));
    let differed = mismatch(ran.iter().map(|u| &u.note));
    for u in ran {
        match act(&report.outcome, u.recheck, res.write) {
            Act::Keep => {}
            Act::Remove(tier) => store::remove(&res.store, tier, &u.key),
            Act::Record(tier) => {
                let (at, commit) = (res.now, res.inputs.commit.clone());
                let proof = Proof { tier, at, commit };
                let (key, parts) = (u.key, *u.parts);
                let record = Record {
                    key,
                    parts,
                    proof,
                    took,
                };
                if let Some(ran) = Ran::of(&report, record) {
                    store::write(&res.store, &ran)?;
                }
            }
        }
    }
    if let (Outcome::Failed(_), Some(proof)) = (&report.outcome, differed) {
        report.outcome = Outcome::Failed(Failure::CacheMismatch(proof));
    }
    Ok(report)
}

#[cfg(kani)]
#[path = "../../tests/proofs/lifecycle.rs"]
mod proofs;

#[cfg(test)]
mod tests;
