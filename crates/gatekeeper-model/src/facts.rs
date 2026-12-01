use crate::{Date, PrivateNames};
use std::time::SystemTime;

/// What a run reads from its environment by name: once, at the edge.
#[derive(Debug)]
#[non_exhaustive]
pub struct Facts {
    /// `DROVER_PRIVATE_NAMES`, one name a line.
    pub names: Option<PrivateNames>,
    /// `GATEKEEPER_HEAD`: the PR's head sha.
    pub head: Option<String>,
    /// `GITHUB_HEAD_REF`: the PR's head branch.
    pub head_ref: Option<String>,
    /// `GATEKEEPER_TODAY`, else the day of `now`, in UTC.
    pub today: Date,
}

impl Facts {
    /// # Errors
    pub fn read(var: &dyn Fn(&str) -> Option<String>, now: SystemTime) -> Result<Facts, String> {
        let given = |name: &str| {
            let value = var(name)?.trim().to_owned();
            Some(value).filter(|v| !v.is_empty())
        };
        let today = match given("GATEKEEPER_TODAY") {
            None => Date::utc(now),
            Some(day) => day.parse().map_err(|e| format!("GATEKEEPER_TODAY: {e}"))?,
        };
        Ok(Facts {
            names: var("DROVER_PRIVATE_NAMES").and_then(|t| PrivateNames::parse(&t)),
            head: given("GATEKEEPER_HEAD"),
            head_ref: given("GITHUB_HEAD_REF"),
            today,
        })
    }

    /// Nothing set, on this day.
    #[must_use]
    pub fn on(today: Date) -> Facts {
        Facts {
            names: None,
            head: None,
            head_ref: None,
            today,
        }
    }
}
