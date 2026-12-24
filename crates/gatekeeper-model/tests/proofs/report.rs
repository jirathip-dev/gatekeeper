use super::{Failure, Host, Millis, Outcome, Secs, judge};

fn host() -> Host {
    if kani::any() {
        Host::Lane
    } else {
        Host::Ci {
            warm_cache: kani::any(),
        }
    }
}

#[kani::proof]
fn a_failed_step_fails_its_gate_on_every_host() {
    let failure = if kani::any() {
        Failure::Timeout
    } else {
        Failure::Exit(kani::any())
    };
    let took = Millis(kani::any());
    assert!(judge(Err(failure), took, Secs(kani::any()), host()).fails());
}

#[kani::proof]
fn time_alone_fails_a_gate_only_over_budget_on_warm_ci() {
    let (took, budget): (u64, u32) = kani::any();
    let host = host();
    let over = took > u64::from(budget) * 1000;
    let warm = matches!(host, Host::Ci { warm_cache: true });
    match judge(Ok(()), Millis(took), Secs(budget), host) {
        Outcome::OverBudget => assert!(over && warm),
        Outcome::Passed { slow } => assert!(slow == over && !(over && warm)),
        _ => unreachable!(),
    }
}
