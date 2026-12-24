use crate::Date;
use serde::{Deserialize, Serialize};
use std::fmt;

/// A day of the week: a gate file's `weekday` narrows a nightly gate to it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Weekday {
    Monday,
    Tuesday,
    Wednesday,
    Thursday,
    Friday,
    Saturday,
    Sunday,
}

impl fmt::Display for Weekday {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.serialize(f)
    }
}

impl Date {
    /// The day of the week, in UTC: 1970-01-01 was a Thursday.
    #[must_use]
    pub fn weekday(self) -> Weekday {
        const WEEK: [Weekday; 7] = [
            Weekday::Thursday,
            Weekday::Friday,
            Weekday::Saturday,
            Weekday::Sunday,
            Weekday::Monday,
            Weekday::Tuesday,
            Weekday::Wednesday,
        ];
        let at = usize::try_from(self.days().rem_euclid(7)).unwrap_or(0);
        WEEK.get(at).copied().unwrap_or(Weekday::Thursday)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_days_run_from_the_thursday_of_1970_both_ways() {
        let first: Date = "1970-01-01".parse().expect("date");
        let days: Vec<String> = (-1..7)
            .map(|i| first.plus(i).weekday().to_string())
            .collect();
        assert_eq!(
            days,
            [
                "wednesday",
                "thursday",
                "friday",
                "saturday",
                "sunday",
                "monday",
                "tuesday",
                "wednesday"
            ]
        );
    }
}
