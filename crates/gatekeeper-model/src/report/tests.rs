use super::*;
use crate::gate::tests::{file, gate};
use crate::{Refusal, Tier};

const WARM: Host = Host::Ci { warm_cache: true };
const COLD: Host = Host::Ci { warm_cache: false };

fn proof() -> Proof {
    Proof {
        tier: Tier::Host,
        at: 0,
        commit: None,
    }
}

fn hit(ms: u64) -> Hit {
    Hit {
        proof: proof(),
        took: Millis(ms),
    }
}

fn ran(outcome: Outcome, ms: u64, cache: Option<CacheNote>) -> GateReport {
    let gate = gate(file("true")).expect("gate");
    let mut r = GateReport::unrun(&gate, outcome);
    assert_eq!((r.took, r.budget), (Millis(0), Secs(5)));
    (r.took, r.cache) = (Millis(ms), cache);
    r
}

#[test]
fn only_a_warm_ci_host_enforces_a_budget_and_only_past_it() {
    let at = |ms, host| judge(Ok(()), Millis(ms), Secs(2), host);
    assert_eq!(at(2000, WARM), Outcome::Passed { slow: false });
    assert_eq!(at(2001, WARM), Outcome::OverBudget);
    for host in [COLD, Host::Lane] {
        assert_eq!(at(2000, host), Outcome::Passed { slow: false });
        assert_eq!(at(2001, host), Outcome::Passed { slow: true });
    }
    let failed = judge(Err(Failure::Timeout), Millis(1), Secs(2), WARM);
    assert_eq!(failed, Outcome::Failed(Failure::Timeout));
    let labels = [WARM, COLD, Host::Lane].map(Host::label);
    assert_eq!(labels, ["ci", "ci (cold cache)", "lane"]);
}

#[test]
fn an_outcome_has_its_word_and_only_a_failure_or_over_budget_fails() {
    for (outcome, word, fails) in [
        (Outcome::Passed { slow: false }, "ok", false),
        (Outcome::Passed { slow: true }, "slow", false),
        (Outcome::Cached(hit(1)), "cached", false),
        (Outcome::Failed(Failure::Exit(1)), "FAIL", true),
        (Outcome::OverBudget, "OVER", true),
        (Outcome::Skipped(Skip::Nightly), "skip", false),
        (Outcome::Off("why".into()), "off", false),
    ] {
        assert_eq!((outcome.word(), outcome.fails()), (word, fails));
    }
    assert_eq!(Millis::from(Duration::from_micros(2_500)), Millis(2));
}

#[test]
fn cache_totals_add_up_each_gates_time_saves_rechecks_and_refusals() {
    let mismatch = || Outcome::Failed(Failure::CacheMismatch(proof()));
    let refused = || Some(CacheNote::Refused(Refusal::Expired));
    let gates = [
        ran(Outcome::Passed { slow: false }, 10, None),
        ran(Outcome::Passed { slow: false }, 20, None),
        ran(Outcome::Cached(hit(300)), 1, None),
        ran(Outcome::Cached(hit(400)), 1, None),
        ran(mismatch(), 5, Some(CacheNote::Rechecked(proof()))),
        ran(mismatch(), 5, Some(CacheNote::Rechecked(proof()))),
        ran(Outcome::OverBudget, 2, refused()),
        ran(Outcome::OverBudget, 2, refused()),
    ];
    let want = CacheTotals {
        gates: 8,
        cached: 2,
        ran: Millis(44),
        saved: Millis(700),
        rechecked: 2,
        differed: 2,
        refused: 2,
    };
    assert_eq!(CacheTotals::of(&gates), want);
}

#[test]
fn a_projects_gate_counts_each_projects_record() {
    let note = || {
        let each = [
            ProjectCache::Ran,
            ProjectCache::Cached(hit(300)),
            ProjectCache::Cached(hit(40)),
            ProjectCache::Rechecked(proof()),
            ProjectCache::Rechecked(proof()),
            ProjectCache::Refused(Refusal::Expired),
            ProjectCache::Refused(Refusal::Expired),
        ];
        let named = each.into_iter().enumerate();
        let named = named.map(|(i, p)| (i.to_string(), p));
        Some(CacheNote::Projects(named.collect()))
    };
    let mismatch = Outcome::Failed(Failure::CacheMismatch(proof()));
    let passed = Outcome::Passed { slow: false };
    let total = |gates: &[GateReport]| {
        let t = CacheTotals::of(gates);
        let counts = [t.gates, t.cached, t.rechecked, t.differed, t.refused];
        (counts, t.ran.0, t.saved.0)
    };
    let one = ran(passed.clone(), 9, note());
    assert_eq!(total(&[one]), ([7, 2, 2, 0, 2], 9, 340));
    let all = [
        ran(passed, 9, note()),
        ran(mismatch.clone(), 9, note()),
        ran(mismatch, 9, note()),
        ran(Outcome::Cached(hit(1)), 9, note()),
    ];
    assert_eq!(total(&all), ([28, 8, 8, 4, 8], 27, 1360));
}
