use super::{clippy, jscpd, machete, oxlint};
use crate::config::is_rel_path;
use crate::health::{coverage, junit};
use crate::ratchet::judge::parse_shrink_list;
use crate::ratchet::trailer::{self, Trailer};
use gatekeeper_model::{CoverageTool, Ended, Glob, Tenths};
use proptest::prelude::*;
use serde_json::json;
use std::collections::BTreeSet;

fn near(words: &'static [&'static str]) -> impl Strategy<Value = String> {
    prop_oneof![
        prop::collection::vec(prop::sample::select(words), 0..12).prop_map(|w| w.concat()),
        any::<String>(),
    ]
}

fn escaped(text: &str) -> String {
    let named = [
        ("&", "&amp;"),
        ("<", "&lt;"),
        (">", "&gt;"),
        ("\"", "&quot;"),
    ];
    named
        .iter()
        .fold(text.to_owned(), |t, (c, e)| t.replace(c, e))
}

proptest! {
    #[test]
    fn prop_a_trailer_survives_its_line(
        record in prop::option::of("[a-z/-]{1,12}"),
        [old, new, issue, ask] in any::<[u32; 4]>(),
        body in "[a-z ]{0,20}",
    ) {
        let name = record.as_ref().map_or_else(String::new, |r| format!("{r} "));
        let text = format!("{body}\n  Ratchet: {name}{old} → {new} (#{issue}, q{ask})\n{body}\n");
        let want = Trailer { record, old, new, issue, ask };
        prop_assert_eq!(trailer::find(&text, "Ratchet"), [want]);
    }

    #[test]
    fn prop_a_law_line_survives_and_any_other_text_is_no_panic(
        law in "[a-z]{1,8}/[a-z-]{1,12}",
        [issue, ask] in any::<[u32; 2]>(),
        noise in near(&["Law: ", "Ratchet: ", "a/b", " (#", "1", ", q", ")", " → ", "\n", "+"]),
    ) {
        let text = format!("Law: {law} (#{issue}, q{ask})");
        prop_assert_eq!(trailer::laws(&text), [law]);
        for law in trailer::laws(&noise) {
            prop_assert!(law.contains('/') && !law.contains(' '));
        }
        prop_assert!(trailer::find(&noise, "Ratchet").len() <= noise.lines().count());
    }

    #[test]
    fn prop_a_config_path_is_one_a_glob_can_name(s in near(&["a", "é", "/", ".", "..", "\\", " "])) {
        prop_assert_eq!(is_rel_path(&s), !s.is_empty() && Glob::try_from(s.clone()).is_ok());
    }

    #[test]
    fn prop_a_shrink_list_survives_its_text(
        paths in prop::collection::btree_set("[a-z]{1,4}(/[a-z.]{1,4}[a-z]){0,2}", 0..6),
        noise in near(&["a", "/", "..", "\n", "#", " ", "b.rs"]),
    ) {
        let text = paths.iter().map(|p| format!("# why\n  {p} \n\n")).collect::<Vec<_>>().concat();
        let got = parse_shrink_list(&text);
        prop_assert_eq!(&got.entries, &paths);
        prop_assert!(got.dupes.is_empty() && got.invalid.is_empty());
        let twice = parse_shrink_list(&format!("{text}{text}"));
        prop_assert_eq!(twice.dupes.into_iter().collect::<BTreeSet<_>>(), paths);
        prop_assert!(parse_shrink_list(&noise).entries.iter().all(|p| is_rel_path(p)));
    }

    #[test]
    fn prop_a_junit_report_survives_its_text(
        cases in prop::collection::vec((any::<String>(), any::<String>(), 0..1_u64 << 50, 0..3_u8), 0..5),
    ) {
        let each = cases.iter().map(|(class, name, ms, ended)| {
            let (class, name) = (escaped(class), escaped(name));
            let time = format!("{}.{:03}", ms / 1000, ms % 1000);
            let body = ["", "<failure/>", "<skipped/>"][usize::from(*ended)];
            format!("<testcase classname=\"{class}\" name=\"{name}\" time=\"{time}\">{body}</testcase>")
        });
        let text = format!("<testsuite>{}</testsuite>", each.collect::<Vec<_>>().concat());
        let got = junit::read(&text).expect("a report");
        let got = got.into_iter().map(|c| {
            let ended = match c.ended {
                Ended::Passed => 0,
                Ended::Failed => 1,
                Ended::Skipped => 2,
            };
            (c.class, c.name, c.took.0, ended)
        });
        prop_assert_eq!(got.collect::<Vec<_>>(), cases);
    }

    #[test]
    fn prop_a_time_of_any_number_is_read_whole_or_refused(secs in any::<u64>(), ms in 0..1000_u64) {
        let text = format!("<testsuite><testcase classname=\"c\" name=\"n\" time=\"{secs}.{ms:03}\"/>");
        let got = junit::read(&text).ok().map(|cases| u128::from(cases[0].took.0));
        prop_assert!(got.is_none_or(|got| got == u128::from(secs) * 1000 + u128::from(ms)));
    }

    #[test]
    fn prop_a_coverage_summary_keeps_its_line_totals([covered, count] in any::<[u64; 2]>()) {
        let rust = json!({"data": [{"totals": {"lines": {"covered": covered, "count": count}}}]});
        let ts = json!({"total": {"lines": {"covered": covered, "total": count}}});
        let want = Tenths::of(covered, count);
        prop_assert!(want.is_none_or(|t| t.0 <= 1000));
        prop_assert_eq!(coverage::totals(CoverageTool::LlvmCov, &rust), want);
        prop_assert_eq!(coverage::totals(CoverageTool::Vitest, &ts), want);
        prop_assert_eq!(coverage::totals(CoverageTool::Vitest, &rust), None);
    }

    #[test]
    fn prop_a_broken_report_is_no_panic(
        xml in near(&["<testsuite", "<testcase", " time=\"", "9", "99999999999999999999", ".", "\"", ">", "/", "</testcase>", " name=\"", " classname=\"", "é"]),
        json in near(&["{", "}", "[", "]", "\"", ":", ",", "9", "message", "/", "é", "\n"]),
        text in near(&["\t", " -- ", ":", "a", "./", "\n", "é"]),
    ) {
        junit::read(&xml).ok();
        jscpd(&json).ok();
        prop_assert!(clippy(&json).is_empty());
        coverage::trailer(&text);
        prop_assert!(machete(&text).iter().all(|l| l.contains(": unused dependency: ")));
    }

    #[test]
    fn prop_a_function_over_its_limit_is_one_line_of_its_own(
        found in prop::collection::btree_map((0..50_u32, "[a-z_]{1,6}"), 1..99_u32, 0..6),
        file in "[a-z]{1,5}\\.rs",
    ) {
        let rust = found.iter().map(|((at, name), max)| {
            let span = json!({"file_name": file, "line_start": at, "text": [{"text": format!("pub fn {name}() {{")}]});
            let message = json!({"message": format!("too many lines (100/{max})"), "code": {"code": "clippy::too_many_lines"}, "spans": [span]});
            format!("{}\n", json!({"reason": "compiler-message", "message": message}))
        });
        let lines = clippy(&rust.collect::<Vec<_>>().concat());
        prop_assert_eq!(lines.iter().collect::<BTreeSet<_>>().len(), found.len());
        for ((_, name), max) in &found {
            let (start, end) = (format!("{file}: fn {name}"), format!("over {max} lines"));
            let own = |l: &String| l.starts_with(&start) && l.ends_with(&end);
            prop_assert!(lines.iter().any(own));
        }
        let ts = found.iter().map(|((at, name), max)| {
            let message = format!("The function `{name}` has too many lines (100). Maximum allowed is {max}.");
            json!({"message": message, "code": "eslint(max-lines-per-function)", "filename": file, "labels": [{"span": {"offset": at}}]})
        });
        let report = json!({"diagnostics": ts.collect::<Vec<_>>()});
        prop_assert_eq!(oxlint(&report).into_iter().collect::<BTreeSet<_>>().len(), found.len());
    }

    #[test]
    fn prop_a_duplication_report_keeps_its_numbers(lines in 0..=u32::MAX, clones in prop::collection::vec(prop::array::uniform3(1..99_u32), 0..4)) {
        let at = |n: u32| json!({"name": "a.rs", "start": n, "end": n});
        let each = clones.iter().map(|[a, b, n]| json!({"firstFile": at(*a), "secondFile": at(*b), "lines": n}));
        let total = json!({"duplicatedLines": lines});
        let report = json!({"statistics": {"total": total, "formats": {"rust": total}}, "duplicates": each.collect::<Vec<_>>()});
        let got = jscpd(&report.to_string()).expect("a report");
        prop_assert_eq!((got.duplicated_lines, got.by_format["rust"], got.clones.len()), (lines, lines, clones.len()));
    }
}
