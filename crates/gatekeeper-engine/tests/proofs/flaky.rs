use super::{Evidence, Verdict, judged};
use gatekeeper_model::{Case, Date, Ended, Flaky, Millis, RunKind, Secs, TestId};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Arguments;
use std::time::{Duration, SystemTime};

fn said(_: Arguments<'_>) -> String {
    String::new()
}

fn case() -> Case {
    Case {
        class: String::new(),
        name: String::new(),
        took: Millis(0),
        ended: if kani::any() {
            Ended::Passed
        } else {
            Ended::Failed
        },
    }
}

fn day(days: u8) -> Date {
    Date::utc(SystemTime::UNIX_EPOCH + Duration::from_secs(u64::from(days) * 86_400))
}

#[kani::proof]
#[kani::unwind(5)]
#[kani::stub(std::fmt::format, said)]
fn a_failed_test_is_a_finding_unless_quarantined_or_sighted() {
    let cases = [case(), case(), case()];
    let runs = [&cases[0], &cases[1], &cases[2]];
    let runs = if kani::any() { &runs[..] } else { &runs[..1] };
    let (since, today): (u8, u8) = kani::any();
    let flaky = [Flaky {
        test: TestId(String::new()),
        since: day(since),
        sha: String::new(),
        issue: None,
    }];
    let listed: bool = kani::any();
    let kind = match kani::any::<u8>() {
        0 => RunKind::PullRequest,
        1 => RunKind::Lane,
        _ => RunKind::Integration,
    };
    let evidence = Evidence {
        runs: &[],
        changed: &BTreeSet::new(),
        slow: &BTreeSet::new(),
        flaky: if listed { &flaky } else { &[] },
        soak: &BTreeMap::new(),
        budget: Secs(1),
        kind,
        root: ".",
        today: day(today),
    };
    let mut out = Verdict::default();
    judged(&cases[0], runs, &evidence, &mut out);
    let failed = runs.iter().filter(|c| c.ended == Ended::Failed).count();
    let held = listed && since <= today && today - since < 7;
    let sighted = kind == RunKind::Integration && failed < runs.len();
    assert!(out.findings.is_empty() == (failed == 0 || held || sighted));
    assert!(out.sighted.is_empty() == (failed == 0 || held || !sighted));
    assert!(out.warnings.is_empty() == (failed == 0 || !(held || sighted)));
    std::mem::forget((out, cases, flaky));
}
