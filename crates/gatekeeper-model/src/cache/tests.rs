use super::*;
use crate::gate::tests::{file, gate};
use crate::{GateFile, Upload};
use serde::de::value::{Error, MapDeserializer};
use std::collections::BTreeSet;

fn proof(tier: Tier, commit: Option<&str>) -> Proof {
    Proof {
        tier,
        at: 0,
        commit: commit.map(str::to_owned),
    }
}

fn of(run: &str, change: &dyn Fn(&mut GateFile)) -> Option<Unkeyed> {
    let mut f = file(run);
    change(&mut f);
    Unkeyed::of(&gate(f).expect("gate"))
}

fn bare(step: Step, versions: &[&str]) -> Option<Unkeyed> {
    let mut g = gate(file("true")).expect("gate");
    g.setup = BTreeSet::new();
    g.steps = vec![step];
    g.versions = versions.iter().map(|v| (*v).to_owned()).collect();
    Unkeyed::of(&g)
}

#[test]
fn an_empty_cache_table_rechecks_one_in_ten_and_keeps_two_weeks() {
    let none: [(&str, u32); 0] = [];
    let read = CacheConfig::deserialize(MapDeserializer::<_, Error>::new(none.into_iter()));
    let config = read.expect("config");
    assert_eq!(config.recheck.get(), 10);
    assert_eq!(config.max_age_days.get(), 14);
    assert_eq!(config.pull_requests, PullRequests::Own);
}

#[test]
fn a_gate_with_no_key_says_why() {
    let tool = |arg: &str| Step::Tool {
        tool: "t".into(),
        args: vec!["-x".into(), arg.into()],
    };
    let with = |arg: &str| {
        let step = tool(arg);
        of("", &|f| (f.run, f.step) = (None, vec![step.clone()]))
    };
    let upload = |f: &mut GateFile| {
        f.upload = vec![Upload {
            name: "shots".into(),
            paths: Vec::new(),
        }];
    };
    assert_eq!(of("true", &|_| ()), None);
    assert_eq!(of("true", &|f| f.cache = false), Some(Unkeyed::OptedOut));
    assert_eq!(of("x {--base}", &|_| ()), Some(Unkeyed::ReadsBase));
    assert_eq!(with("{--base}"), Some(Unkeyed::ReadsBase));
    assert_eq!(with("{--pr-body}"), Some(Unkeyed::ReadsPullRequest));
    assert_eq!(with("a"), None);
    assert_eq!(of("true", &upload), Some(Unkeyed::KeepsFiles));
    let run = || Step::Run { run: "true".into() };
    let check = Step::Check {
        check: "arch".into(),
    };
    assert_eq!(bare(run(), &[]), Some(Unkeyed::NoVersion));
    assert_eq!(bare(run(), &["sh --version"]), None);
    assert_eq!(bare(check, &[]), None);
}

#[test]
fn a_cache_line_names_its_reason_tier_and_commit() {
    for (why, want) in [
        (Unkeyed::OptedOut, "cache = false"),
        (Unkeyed::ReadsBase, "reads the base"),
        (Unkeyed::ReadsPullRequest, "reads the PR body"),
        (Unkeyed::KeepsFiles, "keeps files"),
        (Unkeyed::NoVersion, "a `run` step with no setup or versions"),
    ] {
        assert_eq!(why.to_string(), want);
    }
    let sha = Some("0123456789");
    for (proof, want) in [
        (proof(Tier::Host, None), "lane run at a dirty tree"),
        (proof(Tier::PullRequest(7), sha), "pr-7 run at 0123456"),
        (
            proof(Tier::Integration, Some("ab")),
            "integration run at ab",
        ),
    ] {
        assert_eq!(proof.to_string(), want);
    }
    assert_eq!(Tier::Host.to_string(), "host");
}

#[test]
fn a_cache_mode_says_what_it_reads_and_writes_or_why_it_is_off() {
    let uses = |write| CacheMode::Use {
        read: vec![Tier::Integration, Tier::PullRequest(7)],
        write,
    };
    for (mode, want) in [
        (CacheMode::Off(Off::NotConfigured), "cache off"),
        (CacheMode::Off(Off::Flag), "cache off: --no-cache"),
        (
            CacheMode::Off(Off::NotAPullRequest),
            "cache off: not a pull request",
        ),
        (
            uses(None),
            "cache reads [\"integration\", \"pr-7\"] writes []",
        ),
        (
            uses(Some(Tier::Host)),
            "cache reads [\"integration\", \"pr-7\"] writes [\"host\"]",
        ),
    ] {
        assert_eq!(mode.to_string(), want);
    }
}

#[test]
fn a_projects_note_counts_what_ran_and_what_was_cached() {
    let cached = || {
        ProjectCache::Cached(Hit {
            proof: proof(Tier::Host, None),
            took: Millis(1),
        })
    };
    let ran = || ProjectCache::Ran;
    let named = [cached(), cached(), ran(), ran(), ran()].into_iter();
    let named = named.enumerate().map(|(i, p)| (i.to_string(), p));
    let note = CacheNote::Projects(named.collect());
    assert_eq!(note.split().as_deref(), Some("3 run, 2 cached"));
    assert_eq!(CacheNote::Refused(Refusal::Expired).split(), None);
}
