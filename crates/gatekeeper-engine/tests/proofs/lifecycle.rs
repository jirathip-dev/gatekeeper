use super::{Act, act, all_hit, mismatch};
use gatekeeper_model::{
    Failure, Hit, Millis, Outcome, Platform, ProjectCache, Proof, Refusal, Skip, Tier,
};

const RUNS: usize = 3;

fn tier() -> Tier {
    match kani::any::<u8>() {
        0 => Tier::Integration,
        1 => Tier::Host,
        _ => Tier::PullRequest(kani::any()),
    }
}

fn proof() -> Proof {
    Proof {
        tier: tier(),
        at: kani::any(),
        commit: None,
    }
}

fn ended() -> Outcome {
    match kani::any::<u8>() {
        0 => Outcome::Passed { slow: kani::any() },
        1 => Outcome::Failed(Failure::Exit(kani::any())),
        2 => Outcome::Failed(Failure::Timeout),
        3 => Outcome::Failed(Failure::MissingTool(String::new())),
        4 => Outcome::Failed(Failure::CannotRunHere(Platform::Macos)),
        5 => Outcome::Skipped(Skip::EmptyShard),
        6 => Outcome::Off(String::new()),
        7 => Outcome::Cached(hit()),
        _ => Outcome::OverBudget,
    }
}

fn hit() -> Hit {
    Hit {
        proof: proof(),
        took: Millis(kani::any()),
    }
}

fn note() -> ProjectCache {
    match kani::any::<u8>() {
        0 => ProjectCache::Ran,
        1 => ProjectCache::Refused(Refusal::Expired),
        2 => ProjectCache::Rechecked(proof()),
        _ => ProjectCache::Cached(hit()),
    }
}

#[kani::proof]
fn only_a_pass_is_recorded_and_a_failed_recheck_deletes_its_record() {
    let (outcome, recheck, write) = (
        ended(),
        kani::any::<bool>().then(tier),
        kani::any::<bool>().then(tier),
    );
    let passed = matches!(outcome, Outcome::Passed { .. });
    let failed = matches!(outcome, Outcome::Failed(_));
    match act(&outcome, recheck, write) {
        Act::Record(tier) => assert!(passed && write == Some(tier)),
        Act::Remove(tier) => assert!(failed && recheck == Some(tier)),
        Act::Keep => assert!(!(passed && write.is_some()) && !(failed && recheck.is_some())),
    }
    std::mem::forget(outcome);
}

#[kani::proof]
#[kani::unwind(4)]
fn a_gate_is_cached_only_when_every_project_hit() {
    let notes = [note(), note()];
    let notes = if kani::any() { &notes[..] } else { &notes[..1] };
    let hits = notes.iter().all(|n| matches!(n, ProjectCache::Cached(_)));
    let rechecked = notes
        .iter()
        .all(|n| matches!(n, ProjectCache::Rechecked(_)));
    assert!(all_hit(notes.iter()).is_some() == hits);
    assert!(mismatch(notes.iter()).is_some() == rechecked);
    assert!(all_hit([].iter()).is_none() && mismatch([].iter()).is_none());
}

#[kani::proof]
#[kani::unwind(5)]
fn a_record_outlives_no_run_that_failed() {
    let (mut held, mut failed) = (false, false);
    for _ in 0..RUNS {
        let recheck = held && kani::any();
        let note = match (held, recheck) {
            (true, true) => ProjectCache::Rechecked(proof()),
            (true, false) => ProjectCache::Cached(hit()),
            _ => ProjectCache::Ran,
        };
        if all_hit([&note].into_iter()).is_some() {
            assert!(held && !failed);
            continue;
        }
        let outcome = ended();
        failed = matches!(outcome, Outcome::Failed(_));
        match act(&outcome, recheck.then_some(Tier::Host), Some(Tier::Host)) {
            Act::Record(_) => held = true,
            Act::Remove(_) => held = false,
            Act::Keep => {}
        }
        assert!(!(held && failed));
        std::mem::forget((note, outcome));
    }
}
