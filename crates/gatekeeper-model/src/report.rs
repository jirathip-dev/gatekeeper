use crate::{
    Affected, CacheNote, Gate, GateId, Hit, Platform, ProjectCache, Proof, Secs, Selected, Shard,
    Sighting, Skip, Tenths, TestFile,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::time::Duration;

/// Milliseconds: a measured time.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Default, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Millis(pub u64);

impl From<Duration> for Millis {
    fn from(d: Duration) -> Self {
        Millis(u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum Host {
    Ci { warm_cache: bool },
    Lane,
}

impl Host {
    #[must_use]
    pub fn budget_mode(self) -> BudgetMode {
        match self {
            Host::Ci { warm_cache: true } => BudgetMode::Enforce,
            _ => BudgetMode::Report,
        }
    }

    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Host::Ci { warm_cache: true } => "ci",
            Host::Ci { warm_cache: false } => "ci (cold cache)",
            Host::Lane => "lane",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BudgetMode {
    Enforce,
    Report,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Outcome {
    Passed { slow: bool },
    Cached(Hit),
    Failed(Failure),
    OverBudget,
    Skipped(Skip),
    Off(String),
}

impl Outcome {
    #[must_use]
    pub fn fails(&self) -> bool {
        matches!(self, Outcome::Failed(_) | Outcome::OverBudget)
    }

    #[must_use]
    pub fn word(&self) -> &'static str {
        match self {
            Outcome::Passed { slow: false } => "ok",
            Outcome::Passed { slow: true } => "slow",
            Outcome::Cached(_) => "cached",
            Outcome::Failed(_) => "FAIL",
            Outcome::OverBudget => "OVER",
            Outcome::Skipped(_) => "skip",
            Outcome::Off(_) => "off",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Failure {
    Exit(i32),
    Timeout,
    MissingTool(String),
    CacheMismatch(Proof),
    CannotRunHere(Platform),
}

/// A finished gate's outcome: its steps' result, its time against its budget on this host.
#[must_use]
pub fn judge(steps: Result<(), Failure>, took: Millis, budget: Secs, host: Host) -> Outcome {
    let over = took.0 > u64::from(budget.0).saturating_mul(1000);
    match (steps, over, host.budget_mode()) {
        (Err(f), _, _) => Outcome::Failed(f),
        (Ok(()), true, BudgetMode::Enforce) => Outcome::OverBudget,
        (Ok(()), slow, _) => Outcome::Passed { slow },
    }
}

#[derive(Debug, Serialize, Deserialize)]
pub struct ProofSource {
    pub schema: u8,
    pub head: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ProofStatus {
    Passed,
    Verified,
    Empty,
    Incomplete,
    Cached,
    Skipped,
    Disabled,
    Failed,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct ProofRun {
    pub law: bool,
    pub kani: bool,
    pub nightly: bool,
    pub status: ProofStatus,
    pub harnesses: Vec<String>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Report {
    pub version: String,
    #[serde(default)]
    pub affected: Option<Affected>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub proofs: Option<ProofSource>,
    pub jobs: Vec<JobReport>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct JobReport {
    pub leg: String,
    pub shard: Shard,
    pub host: Host,
    pub setup: Millis,
    pub gates: Vec<GateReport>,
}

#[derive(Debug, Serialize, Deserialize)]
#[non_exhaustive]
pub struct GateReport {
    pub id: GateId,
    pub outcome: Outcome,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub proof: Option<ProofRun>,
    pub took: Millis,
    pub budget: Secs,
    pub log: String,
    #[serde(default)]
    pub kept: Vec<Kept>,
    /// The project roots the gate ran over: the run's selected tests.
    #[serde(default)]
    pub projects: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cache: Option<CacheNote>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub selection: Option<Selected>,
    /// Each test file's time, from the JSON report a `[select]` gate's line wrote to `{report}`.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub files: BTreeMap<TestFile, Millis>,
    /// A `[coverage]` gate's line coverage, from the summary its line left.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub coverage: Option<Tenths>,
    /// The tests of a timed gate that failed, then passed on a rerun, on the integration branch.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub flaky: Vec<Sighting>,
}

impl GateReport {
    /// A gate that did not run, or has not yet: its outcome and budget, no time, no log, nothing kept.
    #[must_use]
    pub fn unrun(gate: &Gate, outcome: Outcome) -> GateReport {
        GateReport {
            id: gate.id.clone(),
            outcome,
            proof: None,
            took: Millis(0),
            budget: gate.budget,
            log: String::new(),
            kept: Vec::new(),
            projects: Vec::new(),
            note: None,
            cache: None,
            selection: None,
            files: BTreeMap::new(),
            coverage: None,
            flaky: Vec::new(),
        }
    }
}

/// What the result cache saved and caught over a run's gates.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct CacheTotals {
    pub gates: u32,
    pub cached: u32,
    pub ran: Millis,
    pub saved: Millis,
    pub rechecked: u32,
    pub differed: u32,
    pub refused: u32,
}

impl CacheTotals {
    #[must_use]
    pub fn of<'a>(gates: impl IntoIterator<Item = &'a GateReport>) -> CacheTotals {
        let mut t = CacheTotals::default();
        for g in gates {
            if let Some(CacheNote::Projects(p)) = &g.cache {
                t.add_projects(g, p.values());
                continue;
            }
            t.gates += 1;
            match &g.outcome {
                Outcome::Cached(hit) => {
                    (t.cached, t.saved.0) = (t.cached + 1, t.saved.0 + hit.took.0);
                }
                _ => t.ran.0 += g.took.0,
            }
            let differed = matches!(g.outcome, Outcome::Failed(Failure::CacheMismatch(_)));
            t.differed += u32::from(differed);
            t.rechecked += u32::from(matches!(g.cache, Some(CacheNote::Rechecked(_))));
            t.refused += u32::from(matches!(g.cache, Some(CacheNote::Refused(_))));
        }
        t
    }

    fn add_projects<'a>(&mut self, g: &GateReport, p: impl Iterator<Item = &'a ProjectCache>) {
        let mut rechecked = 0;
        for note in p {
            self.gates += 1;
            match note {
                ProjectCache::Cached(hit) => {
                    (self.cached, self.saved.0) = (self.cached + 1, self.saved.0 + hit.took.0);
                }
                ProjectCache::Rechecked(_) => rechecked += 1,
                ProjectCache::Refused(_) => self.refused += 1,
                ProjectCache::Ran => {}
            }
        }
        self.rechecked += rechecked;
        if !matches!(g.outcome, Outcome::Cached(_)) {
            self.ran.0 += g.took.0;
        }
        if matches!(g.outcome, Outcome::Failed(Failure::CacheMismatch(_))) {
            self.differed += rechecked;
        }
    }
}

/// An upload's files, by their repo paths; a copy of each is under `files/<name>/` of the out folder.
#[derive(Debug, Serialize, Deserialize)]
pub struct Kept {
    pub name: String,
    pub files: Vec<String>,
}

#[cfg(kani)]
#[path = "../tests/proofs/report.rs"]
mod proofs;
