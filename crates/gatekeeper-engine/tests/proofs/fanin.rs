use super::{torn, unmet};
use gatekeeper_model::{Decision, Failure, Hit, Millis, Outcome, Proof, Skip, Tier};

fn skip() -> Skip {
    match kani::any::<u8>() {
        0 => Skip::OutOfScope,
        1 => Skip::NoAffectedProject,
        2 => Skip::AfterFailed,
        3 => Skip::EmptyShard,
        4 => Skip::Nightly,
        5 => Skip::NotNightly,
        _ => Skip::IgnoredOnly,
    }
}

fn planned() -> Decision {
    match kani::any::<u8>() {
        0 => Decision::Run,
        1 => Decision::Off(String::new()),
        _ => Decision::Skip(skip()),
    }
}

fn outcome() -> Outcome {
    match kani::any::<u8>() {
        0 => Outcome::Passed { slow: kani::any() },
        1 => Outcome::Failed(Failure::Exit(kani::any())),
        2 => Outcome::OverBudget,
        3 => Outcome::Off(String::new()),
        4 => Outcome::Cached(Hit {
            proof: Proof {
                tier: Tier::Integration,
                at: 0,
                commit: None,
            },
            took: Millis(0),
        }),
        _ => Outcome::Skipped(skip()),
    }
}

#[kani::proof]
fn a_missing_failed_or_unrun_gate_is_never_green() {
    let (planned, got) = (planned(), kani::any::<bool>().then(outcome));
    let green = unmet(&planned, got.as_ref()).is_none();
    let ran = matches!(got, Some(Outcome::Passed { .. } | Outcome::Cached(_)));
    let empty = matches!(got, Some(Outcome::Skipped(Skip::EmptyShard)));
    let failed = got.as_ref().is_some_and(Outcome::fails);
    let waited = matches!(got, Some(Outcome::Skipped(Skip::AfterFailed)));
    if planned == Decision::Run {
        assert!(green == (ran || empty));
    } else {
        assert!(green == (got.is_some() && !failed && !waited));
    }
    std::mem::forget((planned, got));
}

#[kani::proof]
#[kani::unwind(5)]
fn shards_that_disagree_or_do_not_run_the_whole_list_are_never_green() {
    let shards: [(u8, u32, u32); 3] = kani::any();
    let (reports, used): (usize, usize) = kani::any();
    kani::assume(used <= shards.len() && used <= reports);
    let shards = &shards[..used];
    let green = torn(reports, shards.iter().copied()).is_none();
    let same = shards.iter().all(|s| s.0 == shards[0].0);
    let mut ran = 0;
    for (_, _, slice) in shards {
        ran += u64::from(*slice);
    }
    let whole = used == 0 || used == reports && ran == u64::from(shards[0].1);
    assert!(green == (same && whole));
}
