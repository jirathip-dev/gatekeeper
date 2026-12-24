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
    tier: Option<Tier>,
    note: ProjectCache,
}

impl<'a> Unit<'a> {
    fn find(res: &Results, projects: &'a [String], (key, parts): (Key, Box<KeyParts>)) -> Unit<'a> {
        let tiers = res.read.iter();
        let found = tiers.filter_map(|t| Some((*t, store::read(&res.store, *t, &key)?)));
        let (tier, note) = lookup::lookup(&key, &parts, found, res);
        let unit = Unit {
            projects,
            key,
            parts,
            tier,
            note,
        };
        if matches!(unit.note, ProjectCache::Refused(Refusal::Expired)) {
            unit.forget(res);
        }
        unit
    }

    fn forget(&self, res: &Results) {
        if let Some(tier) = self.tier {
            store::remove(&res.store, tier, &self.key);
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

fn all_hit(found: &[Unit]) -> Option<Hit> {
    let hits = found.iter().filter_map(|u| match &u.note {
        ProjectCache::Cached(hit) => Some(hit),
        _ => None,
    });
    let hits: Vec<&Hit> = hits.collect();
    let first = hits.first().filter(|_| hits.len() == found.len())?;
    let took = Millis(hits.iter().map(|h| h.took.0).sum());
    let proof = first.proof.clone();
    Some(Hit { proof, took })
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
    if let Some(hit) = all_hit(&found) {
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

fn settle(res: &Results, mut report: GateReport, ran: Vec<Unit>) -> Result<GateReport> {
    if matches!(report.outcome, Outcome::Failed(_)) {
        let rechecked = |u: &Unit| match &u.note {
            ProjectCache::Rechecked(proof) => {
                u.forget(res);
                Some(proof.clone())
            }
            _ => None,
        };
        let proofs: Vec<Option<Proof>> = ran.iter().map(rechecked).collect();
        if let Some(Some(proof)) = proofs.into_iter().reduce(Option::and) {
            report.outcome = Outcome::Failed(Failure::CacheMismatch(proof));
        }
    }
    let Some(tier) = res.write else {
        return Ok(report);
    };
    let took = Millis(report.took.0 / u64::try_from(ran.len()).unwrap_or(1).max(1));
    for u in ran {
        let record = Record {
            key: u.key,
            parts: *u.parts,
            proof: Proof {
                tier,
                at: res.now,
                commit: res.inputs.commit.clone(),
            },
            took,
        };
        if let Some(ran) = Ran::of(&report, record) {
            store::write(&res.store, &ran)?;
        }
    }
    Ok(report)
}
