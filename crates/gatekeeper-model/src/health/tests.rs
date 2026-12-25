use super::*;
use serde::de::value::{Error, MapDeserializer};
use std::time::Duration;

fn lines(test: u64, src: u64) -> Lines {
    Lines { test, src }
}

#[test]
fn a_ratio_is_in_hundredths_rounded_up_and_no_src_line_counts_as_one() {
    for (test, src, want) in [(3, 2, 150), (1, 3, 34), (5, 0, 500), (0, 7, 0), (0, 0, 0)] {
        assert_eq!(lines(test, src).ratio(), want, "{test}/{src}");
    }
    assert_eq!(lines(1, 2) + lines(30, 40), lines(31, 42));
}

#[test]
fn a_ceiling_fits_on_the_grid_from_one_up_and_holds_its_own_ratio() {
    for (test, want) in [(40, 100), (100, 100), (101, 105), (105, 105), (106, 110)] {
        assert_eq!(Ceiling::fits(lines(test, 100)).hundredths(), want, "{test}");
    }
    let at: Ceiling = "1.05".parse().expect("ceiling");
    assert!(at.holds(lines(105, 100)));
    assert!(!at.holds(lines(106, 100)));
}

#[test]
fn a_ceiling_reads_and_prints_two_decimals_and_refuses_what_is_off_the_grid() {
    for (text, want) in [
        ("1.30", "1.30"),
        ("1", "1.00"),
        ("1.3", "1.30"),
        ("2.05", "2.05"),
    ] {
        let got = text.parse::<Ceiling>().expect(text);
        assert_eq!(got.to_string(), want);
    }
    for bad in ["0.95", "1.02", "1.005", "x", "1.x", ""] {
        let err = bad.parse::<Ceiling>().expect_err(bad);
        assert_eq!(
            err,
            format!("`{bad}` is no ceiling: a multiple of 0.05, at least 1.00")
        );
    }
}

#[test]
fn every_day_of_800_years_prints_parses_and_counts_as_a_plain_calendar_does() {
    let first: Date = "1600-01-01".parse().expect("first");
    let (mut y, mut m, mut d) = (1600, 1, 1);
    for i in 0..292_194 {
        let date = first.plus(i);
        assert_eq!(date.civil(), (y, m, d));
        assert_eq!(Date::of(y, m, d), date, "{y}-{m}-{d}");
        let leap = y % 4 == 0 && (y % 100 != 0 || y % 400 == 0);
        let last = match m {
            2 => 28 + i64::from(leap),
            4 | 6 | 9 | 11 => 30,
            _ => 31,
        };
        d += 1;
        if d > last {
            (m, d) = (m + 1, 1);
        }
        if m > 12 {
            (y, m) = (y + 1, 1);
        }
    }
    assert_eq!((y, m, d), (2400, 1, 1));
    assert_eq!(first.days(), -135_140);
}

#[test]
fn a_date_is_the_utc_day_and_text_that_is_no_day_is_refused() {
    let at = |secs| Date::utc(SystemTime::UNIX_EPOCH + Duration::from_secs(secs));
    assert_eq!(at(86_399).to_string(), "1970-01-01");
    assert_eq!(at(3 * 86_400 + 5).to_string(), "1970-01-04");
    let day = Date::try_from("2026-11-25".to_owned()).expect("day");
    assert_eq!(String::from(day), "2026-11-25");
    for bad in ["2026-02-30", "2026-1-01", "2026-13-01", "2026-01", "today"] {
        let err = bad.parse::<Date>().expect_err(bad);
        assert_eq!(err, format!("`{bad}` is no date (YYYY-MM-DD)"));
    }
}

#[test]
fn coverage_is_tenths_of_a_percent_rounded_down_and_never_over_the_whole() {
    for (covered, count, want) in [(714, 1000, 714), (1, 3, 333), (5, 3, 1000), (0, 5, 0)] {
        assert_eq!(Tenths::of(covered, count), Some(Tenths(want)));
    }
    assert_eq!(Tenths::of(1, 0), None);
    for (text, want) in [("71.4", 714), ("100.0", 1000), ("5", 50), ("0.3", 3)] {
        assert_eq!(text.parse(), Ok(Tenths(want)));
    }
    assert_eq!(Tenths(714).to_string(), "71.4");
    for bad in ["100.1", "5.25", "5.", "x"] {
        let err = bad.parse::<Tenths>().expect_err(bad);
        let want = format!("`{bad}` is no coverage: a percent with one decimal, 0.0 to 100.0");
        assert_eq!(err, want);
    }
}

#[test]
fn a_quarantine_is_seven_days_its_first_one_counted() {
    let flaky = Flaky {
        test: TestId("app a".into()),
        since: "2026-12-28".parse().expect("since"),
        sha: String::new(),
        issue: None,
    };
    assert_eq!(flaky.until().to_string(), "2027-01-03");
}

#[test]
fn a_timed_table_reads_from_the_repo_root_and_a_case_is_named_by_class_and_name() {
    let keys = [("runner", "nextest"), ("junit", "junit.xml")];
    let timed = Timed::deserialize(MapDeserializer::<_, Error>::new(keys.into_iter()));
    assert_eq!(timed.expect("timed").root, ".");
    let case = Case {
        class: "app::it".into(),
        name: "adds".into(),
        took: Millis(1),
        ended: Ended::Passed,
    };
    assert_eq!(case.id().to_string(), "app::it adds");
}
