use super::{CacheConfig, CacheMode, Event, PullRequests, Tier, mode};
use std::num::NonZeroU32;

const INTEGRATION: &str = "staging";

fn config() -> CacheConfig {
    CacheConfig {
        recheck: NonZeroU32::MIN,
        max_age_days: NonZeroU32::MIN,
        pull_requests: if kani::any() {
            PullRequests::Own
        } else {
            PullRequests::Read
        },
    }
}

fn event() -> Event {
    let branch = if kani::any() { INTEGRATION } else { "main" };
    match kani::any::<u8>() {
        0 => Event::Lane,
        1 => Event::PullRequest {
            number: kani::any(),
        },
        2 => Event::Push {
            branch: branch.to_owned(),
        },
        _ => Event::Other,
    }
}

#[kani::proof]
#[kani::unwind(10)]
fn each_run_uses_only_the_tiers_it_is_trusted_with() {
    let (config, event) = (config(), event());
    let (full, no_cache): (bool, bool) = kani::any();
    let on = kani::any::<bool>().then_some(&config);
    let CacheMode::Use { read, write } = mode(on, &event, full, no_cache, INTEGRATION) else {
        let push = matches!(&event, Event::Push { branch } if branch != INTEGRATION);
        assert!(on.is_none() || no_cache || push || event == Event::Other);
        return;
    };
    assert!(on.is_some() && !no_cache);
    assert!(!full || read.is_empty());
    let every = |ok: &dyn Fn(Tier) -> bool| read.iter().all(|t| ok(*t));
    match event {
        Event::Lane => assert!(every(&|t| t == Tier::Host) && write == Some(Tier::Host)),
        Event::PullRequest { number } => {
            let own = Tier::PullRequest(number);
            assert!(every(&|t| t == own || t == Tier::Integration));
            assert!(write.is_none_or(|t| t == own));
        }
        Event::Push { branch } => {
            assert!(branch == INTEGRATION);
            assert!(read.is_empty() && write == Some(Tier::Integration));
        }
        Event::Other => unreachable!(),
    }
}
