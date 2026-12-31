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
    /// The checked-out branch, from git; `None` on a detached head.
    pub head_ref: Option<String>,
    /// The integration branch, from git, when the run names no `--base`: its laws hold too.
    pub tip: Option<String>,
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
            ..Facts::on(today)
        })
    }

    /// Nothing set, on this day.
    #[must_use]
    pub fn on(today: Date) -> Facts {
        Facts {
            names: None,
            head: None,
            head_ref: None,
            tip: None,
            today,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn facts_are_read_trimmed_and_an_empty_one_is_not_set() {
        let read = |today: &'static str| {
            let var = move |name: &str| match name {
                "GATEKEEPER_TODAY" => Some(today.to_owned()),
                "GATEKEEPER_HEAD" => Some(" abc \n".to_owned()),
                "DROVER_PRIVATE_NAMES" => Some("north\nsouth\n".to_owned()),
                _ => None,
            };
            Facts::read(&var, SystemTime::UNIX_EPOCH)
        };
        let facts = read("2026-12-24").expect("facts");
        assert_eq!(facts.today.to_string(), "2026-12-24");
        assert_eq!(facts.head.as_deref(), Some("abc"));
        assert_eq!(facts.names.map(|n| n.count()), Some(2));
        assert_eq!(read(" ").expect("facts").today.to_string(), "1970-01-01");
        let err = read("soon").expect_err("no day");
        assert_eq!(err, "GATEKEEPER_TODAY: `soon` is no date (YYYY-MM-DD)");
    }
}
