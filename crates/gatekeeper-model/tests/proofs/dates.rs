use crate::{Date, Flaky, TestId};

const FIRST: i64 = -719_528;
const LAST: i64 = 2_932_896;

fn day() -> Date {
    let days: i32 = kani::any();
    let days = i64::from(days);
    kani::assume((FIRST..=LAST).contains(&days));
    Date { days }
}

fn length(y: i64, m: i64) -> i64 {
    match m {
        2 if y % 4 == 0 && (y % 100 != 0 || y % 400 == 0) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

#[kani::proof]
fn a_date_survives_its_civil_form() {
    let date = day();
    let (y, m, d) = date.civil();
    assert!((0..=9999).contains(&y));
    assert!((1..=12).contains(&m));
    assert!(1 <= d && d <= length(y, m));
    assert!(Date::of(y, m, d) == date);
}

#[kani::proof]
fn weekdays_repeat_every_seven_days_and_never_before() {
    let date = day();
    let ahead: u8 = kani::any();
    kani::assume(ahead <= 7);
    let same = date.plus(i64::from(ahead)).weekday() == date.weekday();
    assert!(same == (ahead % 7 == 0));
}

#[kani::proof]
fn a_quarantine_holds_seven_days() {
    let flaky = Flaky {
        test: TestId(String::new()),
        since: day(),
        sha: String::new(),
        issue: None,
    };
    let today = day();
    let held = flaky.since <= today && today <= flaky.until();
    let age = today.days() - flaky.since.days();
    assert!(held == (0..7).contains(&age));
}
