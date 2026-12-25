use super::*;
use crate::gate::tests::{file, gate, globs};
use serde::de::IntoDeserializer;
use serde::de::value::Error;

fn graph(projects: &[(&str, &[&str])]) -> Graph {
    let own = |s: &&str| (*s).to_owned();
    let each = projects.iter();
    let each = each.map(|(root, needs)| (own(root), needs.iter().map(own).collect()));
    Graph {
        projects: each.collect(),
    }
}

#[test]
fn a_file_belongs_to_the_deepest_project_it_lies_under() {
    let g = graph(&[(".", &[]), ("a", &[]), ("a/b", &[])]);
    for (file, want) in [
        ("a/b/x.rs", "a/b"),
        ("a/bc/x.rs", "a"),
        ("ab/x.rs", "."),
        ("x", "."),
    ] {
        assert_eq!(g.owner(file).map(String::as_str), Some(want), "{file}");
    }
    assert_eq!(graph(&[("a", &[])]).owner("b/x.rs"), None);
}

#[test]
fn a_reach_follows_needs_through_other_projects_and_ends_on_a_cycle() {
    let g = graph(&[("a", &["b"]), ("b", &["c"]), ("c", &["a"]), ("d", &["a"])]);
    let want = ["a", "b", "c"].map(str::to_owned);
    assert_eq!(g.reach(&["a".to_owned()]), BTreeSet::from(want));
    assert_eq!(g.reach(&[]), BTreeSet::new());
}

#[test]
fn a_projects_result_reads_its_reach_the_config_and_the_outside_files_that_widen_it() {
    let w = Workspace {
        graph: graph(&[("a", &[]), ("b", &[])]),
        ignore: globs(&["docs/**"]),
    };
    let unit = gate(file("true")).expect("gate");
    let reach = BTreeSet::from(["a".to_owned()]);
    let reads = |f: &str| w.reads(&unit, &reach, f);
    assert!(reads("a/x.rs") && reads(".gatekeeper/config.toml") && reads("ci/x.sh"));
    assert!(!reads("b/x.rs") && !reads("docs/x.md"));
}

#[test]
fn what_a_run_covers_says_why_it_is_every_project() {
    let two = BTreeSet::from(["a".to_owned(), "b".to_owned()]);
    let outside = Widened::OutsideEveryProject("ci/x".into());
    for (affected, want) in [
        (Affected::Projects(two), "2 affected projects: a b"),
        (
            Affected::All(Widened::NotAPullRequest),
            "every project: not a change",
        ),
        (
            Affected::All(Widened::Forced),
            "every project: --all or scope full",
        ),
        (
            Affected::All(Widened::NoBase),
            "every project: no base to diff",
        ),
        (
            Affected::All(outside),
            "every project: `ci/x` is outside every project",
        ),
    ] {
        assert_eq!(affected.to_string(), want);
    }
}

#[test]
fn shards_are_a_count_of_one_or_more() {
    let read = |n: u32| Shards::deserialize(IntoDeserializer::<Error>::into_deserializer(n));
    assert_eq!(read(3).map(u32::from), Ok(3));
    assert_eq!(u32::from(Shards::default()), 1);
    let zero = Shards::try_from(ShardsFile::Count(0));
    assert_eq!(zero, Err("`shards` is a count of 1 or more"));
    let retired = Shards::try_from(ShardsFile::Retired(serde::de::IgnoredAny));
    let retired = retired.expect_err("retired");
    assert!(retired.starts_with("retired key: "), "{retired}");
}

#[test]
fn a_shard_is_one_of_its_count() {
    for good in ["1/1", "2/3", "3/3"] {
        let shard = Shard::try_from(good.to_owned()).expect(good);
        assert_eq!(String::from(shard), good);
    }
    for bad in ["4/3", "0/3", "1/0", "1", "a/b"] {
        let err = Shard::try_from(bad.to_owned()).expect_err(bad);
        assert_eq!(err, format!("`{bad}` is not a shard (i/n, 1 <= i <= n)"));
    }
}
