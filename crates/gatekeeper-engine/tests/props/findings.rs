use super::change::{Changed, Grown, Laws, Touched, law_changes, shrink_count_touched};
use super::{folder, judge};
use crate::check::ratchet::judged;
use gatekeeper_model::{Glob, SetName, ShrinkCount};
use proptest::prelude::*;
use std::collections::BTreeSet;

const FILES: [&str; 4] = ["proofs/a.rs", "proofs/b.rs", "src/a.rs", "gates/law-a.toml"];

fn entries() -> impl Strategy<Value = Vec<(String, String)>> {
    let status = prop::sample::select(vec!["A", "M", "D"]);
    let file = prop::sample::subsequence(FILES.to_vec(), 0..=FILES.len());
    (file, prop::collection::vec(status, FILES.len())).prop_map(|(files, status)| {
        let each = status.into_iter().zip(files);
        each.map(|(s, f)| (s.to_owned(), f.to_owned())).collect()
    })
}

fn line(kind: &str, name: &str, well_formed: bool) -> String {
    match (kind, well_formed) {
        ("Law", true) => format!("Law: {name} (#1, q2)\n"),
        ("Law", false) => format!("Law: {name} (#1)\n"),
        (_, true) => format!("Ratchet: {name} 1 → 2 (#1, q2)\n"),
        _ => format!("Ratchet: {name} 1 -> 2 (#1, q2)\n"),
    }
}

proptest! {
    #[test]
    fn prop_a_finding_is_cleared_only_by_its_own_well_formed_trailer(
        [ratchet, law] in any::<[Option<bool>; 2]>(),
        (named, kind) in (0..3_usize, 0..3_usize),
    ) {
        let names = ["rust/fmt", "shrink-old", "local/law-a"];
        let (own, law_line) = (names[kind], law.map(|ok| line("Law", names[named], ok)));
        let raised = ratchet.map(|ok| line("Ratchet", names[named], ok));
        let bodies = raised.into_iter().chain(law_line).collect::<Vec<_>>().concat();
        let (name, why) = (own.to_owned(), String::new);
        let grown = Grown { list: why(), gate: name.clone(), added: 1 };
        let touched = Touched { file: why(), count: name.clone(), why: why() };
        let changed = Changed { file: why(), why: why(), law: name };
        let found = match kind {
            0 => judged(&[grown], &[], &[], &bodies),
            1 => judged(&[], &[touched], &[], &bodies),
            _ => judged(&[], &[], &[changed], &bodies),
        };
        let line = if kind == 2 { law } else { ratchet };
        let cleared = named == kind && line == Some(true);
        prop_assert_eq!(found.is_empty(), cleared, "{}: {:?}", bodies, found);
    }

    #[test]
    fn prop_a_law_moves_only_with_a_change_named(
        entries in entries(),
        (was_off, is_off) in any::<(bool, bool)>(),
    ) {
        let gate = "gates/law-a.toml";
        let holds = vec![Glob::try_from("proofs/*.rs".to_owned()).expect("glob")];
        let laws = Laws::from([("local/law-a".to_owned(), (gate.to_owned(), holds))]);
        let off = |on: bool| -> BTreeSet<String> {
            on.then(|| "local/law-a".to_owned()).into_iter().collect()
        };
        let found = law_changes(&laws, &entries, (&off(was_off), &off(is_off)));
        let held = |(s, f): &&(String, String)| f.starts_with("proofs/") && s != "A" || f == gate;
        let want = entries.iter().filter(held).count() + usize::from(is_off && !was_off);
        prop_assert_eq!(found.len(), want);
        prop_assert!(found.iter().all(|c| c.law == "local/law-a"));
    }

    #[test]
    fn prop_a_ceiling_folder_only_falls_and_no_file_of_it_is_touched(
        ceilings in prop::collection::vec((0..9_u32, prop::sample::select(vec!["A", "M", "D", "-"])), 0..5),
    ) {
        let each = ceilings.iter().enumerate();
        let each = each.map(|(i, (n, status))| (format!("{i}.toml"), *n, *status));
        let each: Vec<(String, u32, &str)> = each.collect();
        let there = each.iter().filter(|(_, _, s)| *s != "D");
        let files: Vec<(String, u32)> = there.map(|(f, n, _)| (f.clone(), *n)).collect();
        let changed = each.iter().filter(|(_, _, s)| *s != "-");
        let changes: Vec<(String, String)> =
            changed.map(|(f, _, s)| ((*s).to_owned(), f.clone())).collect();
        let found = folder::broken(&files, &changes, "");
        let old = each.iter().filter(|(_, _, s)| ["M", "-"].contains(s)).map(|e| e.1).min();
        let bad = |(_, n, s): &&(String, u32, &str)| match *s {
            "A" => old.is_some_and(|old| *n >= old),
            s => s != "-",
        };
        let want: BTreeSet<&String> = each.iter().filter(bad).map(|e| &e.0).collect();
        prop_assert_eq!(found.iter().map(|(f, _)| f).collect::<BTreeSet<_>>(), want);
    }

    #[test]
    fn prop_a_list_grows_exactly_by_its_new_lines(
        before in prop::collection::btree_set("[a-c]\\.rs: fn [a-c]", 0..6),
        kept in prop::collection::vec(any::<bool>(), 6),
        new in prop::collection::btree_set("[a-c]\\.rs: fn [d-f]", 0..3),
    ) {
        let text = |lines: &[&String]| lines.iter().map(|l| format!("{l}\n")).collect::<Vec<_>>().concat();
        let was: Vec<&String> = before.iter().collect();
        let kept = was.iter().zip(kept).filter(|(_, keep)| *keep).map(|(l, _)| *l);
        let now: Vec<&String> = kept.chain(&new).collect();
        let added = judge::added(&text(&was), &text(&now));
        prop_assert_eq!(added, new.into_iter().collect::<Vec<_>>());
    }

    #[test]
    fn prop_a_shrink_count_keeps_its_name_and_command(
        (was, now) in ("[a-b]", "[a-b]"),
        (old, new) in ("(x| y )", "(x|y)"),
        there in any::<bool>(),
    ) {
        let count = |name: &str, run: &str| ShrinkCount {
            name: SetName::try_from(name.to_owned()).expect("name"),
            run: run.to_owned(),
        };
        let head = if there { vec![count(&now, &new)] } else { Vec::new() };
        let held = there && was == now && old.trim() == new;
        prop_assert_eq!(shrink_count_touched(&count(&was, &old), &head).is_none(), held);
    }
}
