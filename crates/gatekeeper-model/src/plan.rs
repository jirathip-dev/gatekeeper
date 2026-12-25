use crate::{
    Affected, Capability, Date, Gate, GateId, PackId, Platform, Shard, Toolchain, Trigger, Weekday,
    When, Workspace,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::fmt;

/// What `check` and `list` narrow the configured gates to.
#[derive(Debug, Default)]
pub struct Filter {
    pub packs: BTreeSet<PackId>,
    pub gate: Option<GateId>,
    pub leg: Option<String>,
    pub shard: Option<Shard>,
    pub trigger: Trigger,
    pub when: When,
    /// The run's day, which a gate's `weekday` reads; `None` runs it any day.
    pub today: Option<Date>,
}

#[derive(Debug, Serialize)]
pub struct Plan {
    /// `None` when the config has no `[scope]`.
    pub affected: Option<Affected>,
    #[serde(skip)]
    pub workspace: Workspace,
    #[serde(skip)]
    pub trigger: Trigger,
    pub jobs: Vec<Job>,
}

#[derive(Debug, Serialize)]
pub struct Job {
    pub leg: String,
    pub shard: Shard,
    pub after: Option<String>,
    pub platform: Platform,
    pub setup: BTreeSet<Toolchain>,
    pub gates: Vec<Planned>,
}

/// `leg` or `leg i/n`: a job's name in a table.
#[must_use]
pub fn job_label(leg: &str, shard: Shard) -> String {
    if shard.of == Shard::ONE.of {
        leg.to_owned()
    } else {
        format!("{leg} {shard}")
    }
}

/// `gates-leg` or `gates-leg-i`: the artifact a job uploads.
#[must_use]
pub fn artifact(leg: &str, shard: Shard) -> String {
    if shard.of == Shard::ONE.of {
        format!("gates-{leg}")
    } else {
        format!("gates-{leg}-{}", shard.index)
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct Planned {
    pub gate: Gate,
    pub decision: Decision,
    /// The affected project roots the gate's `projects` match: its `{projects}`.
    pub projects: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Decision {
    Run,
    Skip(Skip),
    Off(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Skip {
    OutOfScope,
    NoAffectedProject,
    AfterFailed,
    CiOnly(Capability),
    EmptyShard,
    Nightly,
    NotNightly,
    IgnoredOnly,
    NotItsDay(Weekday),
}

impl fmt::Display for Skip {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Skip::OutOfScope => f.write_str("no changed file matches its paths"),
            Skip::NoAffectedProject => f.write_str("no affected project matches its projects"),
            Skip::AfterFailed => f.write_str("the leg it runs after failed or left no report"),
            Skip::CiOnly(c) => write!(f, "CI only on a lane's host: needs {c}"),
            Skip::EmptyShard => f.write_str("no selected test file fell in this shard"),
            Skip::Nightly => f.write_str("a nightly gate: it runs with `check --nightly`"),
            Skip::NotNightly => f.write_str("a `--nightly` run runs nightly gates only"),
            Skip::IgnoredOnly => f.write_str("every changed file matches [scope] ignore"),
            Skip::NotItsDay(day) => {
                write!(
                    f,
                    "a weekly gate: it runs on {day} (or name it with --gate)"
                )
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_job_names_its_shard_only_when_it_has_more_than_one() {
        let shard = Shard::try_from("2/3".to_owned()).expect("shard");
        assert_eq!(job_label("rust", Shard::ONE), "rust");
        assert_eq!(job_label("rust", shard), "rust 2/3");
        assert_eq!(artifact("rust", Shard::ONE), "gates-rust");
        assert_eq!(artifact("rust", shard), "gates-rust-2");
    }

    #[test]
    fn a_skipped_gate_says_why() {
        for (skip, want) in [
            (Skip::OutOfScope, "no changed file matches its paths"),
            (
                Skip::NoAffectedProject,
                "no affected project matches its projects",
            ),
            (
                Skip::AfterFailed,
                "the leg it runs after failed or left no report",
            ),
            (
                Skip::CiOnly(Capability::Containers),
                "CI only on a lane's host: needs containers",
            ),
            (Skip::EmptyShard, "no selected test file fell in this shard"),
            (
                Skip::Nightly,
                "a nightly gate: it runs with `check --nightly`",
            ),
            (
                Skip::NotNightly,
                "a `--nightly` run runs nightly gates only",
            ),
            (
                Skip::IgnoredOnly,
                "every changed file matches [scope] ignore",
            ),
            (
                Skip::NotItsDay(Weekday::Sunday),
                "a weekly gate: it runs on sunday (or name it with --gate)",
            ),
        ] {
            assert_eq!(skip.to_string(), want);
        }
    }
}
