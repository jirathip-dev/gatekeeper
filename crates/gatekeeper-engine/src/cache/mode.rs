use gatekeeper_model::{CacheConfig, CacheMode, Event, Off, PullRequests, Tier};

/// Which tiers a run reads and writes: no pull request writes the integration tier, no push reads.
#[must_use]
pub fn mode(
    config: Option<&CacheConfig>,
    event: &Event,
    full: bool,
    no_cache: bool,
    integration: &str,
) -> CacheMode {
    let Some(config) = config else {
        return CacheMode::Off(Off::NotConfigured);
    };
    if no_cache {
        return CacheMode::Off(Off::Flag);
    }
    let (read, write) = match event {
        Event::Lane => (vec![Tier::Host], Some(Tier::Host)),
        Event::PullRequest { number } => {
            let own = Tier::PullRequest(*number);
            match config.pull_requests {
                PullRequests::Own => (vec![Tier::Integration, own], Some(own)),
                PullRequests::Read => (vec![Tier::Integration], None),
            }
        }
        Event::Push { branch } if branch == integration => (Vec::new(), Some(Tier::Integration)),
        Event::Push { .. } | Event::Other => return CacheMode::Off(Off::NotAPullRequest),
    };
    let read = if full { Vec::new() } else { read };
    CacheMode::Use { read, write }
}

#[cfg(kani)]
#[path = "../../tests/proofs/mode.rs"]
mod proofs;
