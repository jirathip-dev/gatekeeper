use gatekeeper_model::{
    Ceiling, Date, Excuses, FailLines, GateId, Glob, Lines, PackId, Place, Prefix, SetName, Shard,
    Tenths,
};
use gatekeeper_model::{Graph, Shards};
use proptest::prelude::*;
use proptest::test_runner::TestCaseResult;
use serde::Deserialize;
use serde::de::IntoDeserializer;
use serde::de::value::Error;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Display;
use std::num::NonZeroU32;
use std::str::FromStr;

fn near(alphabet: &'static str) -> impl Strategy<Value = String> {
    let chars: Vec<char> = alphabet.chars().collect();
    prop_oneof![
        prop::collection::vec(prop::sample::select(chars), 0..24)
            .prop_map(|c| c.into_iter().collect()),
        any::<String>(),
    ]
}

fn reads_only_what_it_writes<T: Display, E>(s: &str, parsed: Result<T, E>) -> TestCaseResult {
    if let Ok(value) = parsed {
        prop_assert_eq!(value.to_string(), s);
    }
    Ok(())
}

fn survives<T: Display + FromStr<Err: std::fmt::Debug> + PartialEq + std::fmt::Debug>(
    value: &T,
) -> TestCaseResult {
    prop_assert_eq!(
        &value.to_string().parse::<T>().expect("its own text"),
        value
    );
    Ok(())
}

fn pack() -> impl Strategy<Value = PackId> {
    let local = [PackId::Local];
    let every: Vec<PackId> = PackId::BUILT_IN.into_iter().chain(local).collect();
    prop::sample::select(every)
}

fn part() -> impl Strategy<Value = String> {
    "[a-z.é]{1,6}".prop_filter("not a name", |p| p != "." && p != "..")
}

fn number() -> impl Strategy<Value = NonZeroU32> {
    (1..=u32::MAX).prop_filter_map("zero", NonZeroU32::new)
}

fn edge() -> impl Strategy<Value = u64> {
    let wraps = [0, u64::from(u32::MAX) / 10, u64::MAX / 100].map(|at| at..at + 200);
    let [zero, tenths, hundredths] = wraps;
    prop_oneof![any::<u64>(), zero, tenths, hundredths]
}

proptest! {
    #[test]
    fn prop_a_gate_id_survives_its_text(pack in pack(), name in "[a-z0-9-]{1,12}") {
        let id = GateId::new(pack, &name).expect("a name");
        prop_assert_eq!(GateId::try_from(id.to_string()), Ok(id));
    }

    #[test]
    fn prop_a_gate_id_reads_only_what_it_writes(s in near("corelt/-9A ")) {
        reads_only_what_it_writes(&s, GateId::try_from(s.clone()))?;
    }

    #[test]
    fn prop_a_shard_survives_its_text((a, b) in (number(), number())) {
        let shard = Shard { index: a.min(b), of: a.max(b) };
        prop_assert_eq!(Shard::try_from(shard.to_string()), Ok(shard));
    }

    #[test]
    fn prop_a_shard_reads_digits_and_a_slash_only(s in near("0129/+ ")) {
        if let Ok(shard) = Shard::try_from(s.clone()) {
            prop_assert!(s.bytes().all(|b| b.is_ascii_digit() || b == b'/'), "{}", s);
            prop_assert!(shard.index <= shard.of);
        }
    }

    #[test]
    fn prop_a_shard_count_is_any_number_but_zero(n in any::<u32>()) {
        let de: serde::de::value::U32Deserializer<Error> = n.into_deserializer();
        prop_assert_eq!(Shards::deserialize(de).map(u32::from).ok(), (n > 0).then_some(n));
    }

    #[test]
    fn prop_a_date_survives_its_text(days in -719_528_i64..=2_932_896) {
        let date = Date::utc(std::time::SystemTime::UNIX_EPOCH).plus(days);
        survives(&date)?;
        prop_assert_eq!(Date::try_from(String::from(date)), Ok(date));
    }

    #[test]
    fn prop_a_date_reads_only_what_it_writes(s in near("0123456789-+")) {
        reads_only_what_it_writes(&s, s.parse::<Date>())?;
    }

    #[test]
    fn prop_a_date_of_any_numbers_is_no_panic((y, m, d) in any::<(i64, i64, i64)>()) {
        let s = format!("{y}-{m}-{d}");
        reads_only_what_it_writes(&s, s.parse::<Date>())?;
    }

    #[test]
    fn prop_a_ceiling_survives_its_text((test, src) in (0..1_u64 << 40, 0..1_u64 << 40)) {
        survives(&Ceiling::fits(Lines { test, src }))?;
    }

    #[test]
    fn prop_a_ceiling_reads_only_a_grid_ratio(s in near("0123456789.+")) {
        if let Ok(ceiling) = s.parse::<Ceiling>() {
            prop_assert!(s.bytes().all(|b| b.is_ascii_digit() || b == b'.'), "{}", s);
            prop_assert!(ceiling.hundredths() >= 100 && ceiling.hundredths() % Ceiling::STEP == 0);
            survives(&ceiling)?;
        }
    }

    #[test]
    fn prop_a_coverage_survives_its_text(tenths in 0..=1000_u32) {
        survives(&Tenths(tenths))?;
    }

    #[test]
    fn prop_a_coverage_reads_only_a_percent(s in near("0123456789.+")) {
        if let Ok(percent) = s.parse::<Tenths>() {
            prop_assert!(s.bytes().all(|b| b.is_ascii_digit() || b == b'.'), "{}", s);
            prop_assert!(percent.0 <= 1000);
            survives(&percent)?;
        }
    }

    #[test]
    fn prop_a_percent_or_ratio_of_any_number_is_read_whole_or_refused(w in edge(), n in 0..100_u64) {
        let ratio = format!("{w}.{n:02}").parse::<Ceiling>().map(Ceiling::hundredths).ok();
        let want = u128::from(w) * 100 + u128::from(n);
        prop_assert!(ratio.is_none_or(|got| u128::from(got) == want));
        let percent = format!("{w}.{}", n % 10).parse::<Tenths>().map(|t| t.0).ok();
        prop_assert_eq!(percent.is_some(), w < 100 || w == 100 && n % 10 == 0);
    }

    #[test]
    fn prop_fail_lines_reads_all_or_a_count_above_zero(n in any::<usize>(), s in near("al0129+")) {
        let want = (n > 0).then_some(FailLines::First(n));
        prop_assert_eq!(n.to_string().parse::<FailLines>().ok(), want);
        let counted = s.bytes().all(|b| b.is_ascii_digit()) && s.bytes().any(|b| b != b'0');
        prop_assert!(s.parse::<FailLines>().is_err() || s == "all" || counted, "{}", s);
    }

    #[test]
    fn prop_a_glob_reads_only_what_it_writes(s in near("ab/*?.\\")) {
        let bad = s.contains('\\') || s.split('/').any(|p| ["", ".", ".."].contains(&p));
        let glob = Glob::try_from(s.clone());
        prop_assert_eq!(glob.is_err(), bad);
        reads_only_what_it_writes(&s, glob)?;
    }

    #[test]
    fn prop_a_path_matches_itself_and_every_wildcard_over_it(
        parts in prop::collection::vec(part(), 1..5),
        at in any::<prop::sample::Index>(),
    ) {
        let path = parts.join("/");
        let with = |wild: &str| {
            let mut parts = parts.clone();
            let at = at.index(parts.len());
            parts[at] = wild.to_owned();
            Glob::try_from(parts.join("/")).expect("glob").matches(&path)
        };
        prop_assert!(Glob::try_from(path.clone()).expect("glob").matches(&path));
        prop_assert!(with("*") && with("**"));
    }

    #[test]
    fn prop_a_set_name_reads_only_what_it_writes(s in near("abz09-_A")) {
        reads_only_what_it_writes(&s, SetName::try_from(s.clone()))?;
    }

    #[test]
    fn prop_a_prefix_claims_the_word_written_after_it(text in "[^{}]{1,8}", word in "[a-z0-9][a-z0-9_-]{0,8}") {
        let prefix = Prefix::try_from(format!("{text}{{name}}")).expect("a prefix");
        let span = format!("{text}{word}");
        prop_assert_eq!(prefix.claim(&span), Some(&*word));
        let after = format!("{span} rest");
        prop_assert_eq!(prefix.claim(&after), Some(&*word));
    }

    #[test]
    fn prop_a_prefix_is_never_a_panic(s in near("a{name}"), span in any::<String>()) {
        if let Ok(prefix) = Prefix::try_from(s) {
            prop_assert!(prefix.claim(&span).is_none_or(|word| span.contains(word)));
        }
    }

    #[test]
    fn prop_excuses_keep_each_glob_and_refuse_an_empty_reason(
        lines in prop::collection::btree_map("[a-z]{1,4}", "[ a]{0,3}", 0..4),
    ) {
        let reasoned = lines.values().all(|why| !why.trim().is_empty());
        let globs: Vec<String> = lines.keys().cloned().collect();
        let got = Excuses::try_from(lines).ok();
        let got = got.map(|e| e.0.into_iter().map(String::from).collect::<Vec<_>>());
        prop_assert_eq!(got, reasoned.then_some(globs));
    }
}

const ROOTS: [&str; 5] = [".", "a", "a/b", "ab", "c"];

fn graph() -> impl Strategy<Value = Graph> {
    let root = || prop::sample::select(ROOTS.to_vec()).prop_map(str::to_owned);
    let needs = prop::collection::btree_set(root(), 0..4);
    let projects: BTreeMapOf = prop::collection::btree_map(root(), needs, 0..6).boxed();
    projects.prop_map(|projects| Graph { projects })
}

type BTreeMapOf = BoxedStrategy<BTreeMap<String, BTreeSet<String>>>;

proptest! {
    #[test]
    fn prop_a_change_selects_the_projects_whose_record_covers_it(
        graph in graph(),
        files in prop::collection::vec("(a|ab|c|a/b|\\.gatekeeper|docs)/[xy]", 1..3),
    ) {
        let widens = |f: &str| !f.starts_with("docs/");
        let places = || files.iter().map(|f| (f, graph.place(f, widens)));
        let hit = graph.affected(places());
        for gated in graph.projects.keys() {
            let reach = graph.reach(std::slice::from_ref(gated));
            let covers = |(_, p): (_, Place<&String>)| p.read_by(|root| reach.contains(root));
            let selected = hit.as_ref().map_or(true, |hit| hit.contains(gated));
            prop_assert_eq!(selected, places().any(covers), "{} {:?}", gated, files);
        }
    }

    #[test]
    fn prop_a_project_reaches_what_a_chain_of_needs_joins(graph in graph()) {
        let roots: Vec<&String> = graph.projects.keys().collect();
        let mut joined: BTreeSet<(&String, &String)> = roots.iter().map(|r| (*r, *r)).collect();
        joined.extend(roots.iter().flat_map(|r| graph.projects[*r].iter().map(move |n| (*r, n))));
        joined.retain(|(_, to)| graph.projects.contains_key(*to));
        for via in &roots {
            for from in &roots {
                for to in &roots {
                    if joined.contains(&(from, via)) && joined.contains(&(via, to)) {
                        joined.insert((from, to));
                    }
                }
            }
        }
        for from in &roots {
            let want: BTreeSet<String> = roots.iter().filter(|to| joined.contains(&(from, to))).map(|r| (*r).clone()).collect();
            prop_assert_eq!(graph.reach(std::slice::from_ref(*from)), want);
        }
    }

    #[test]
    fn prop_a_gatekeeper_file_lies_in_no_project(graph in graph(), widens in any::<bool>()) {
        let place = graph.place(".gatekeeper/config.toml", |_| widens);
        prop_assert_eq!(place, if widens { Place::Shared } else { Place::Config });
    }

    #[test]
    fn prop_a_file_is_owned_by_the_deepest_root_over_it(graph in graph(), file in "(a|ab|c|a/b)/[xy]") {
        let over = |root: &&String| *root == "." || file.starts_with(&format!("{root}/"));
        let deepest = graph.projects.keys().filter(over).max_by_key(|r| (*r != ".", r.len()));
        prop_assert_eq!(graph.owner(&file), deepest);
    }
}
