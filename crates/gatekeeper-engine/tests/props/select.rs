use super::select;
use gatekeeper_model::{
    Change, ChangeKind, Evidence, Full, Glob, Graph, Select, Selection, TestFile, Trigger, Widened,
};
use proptest::prelude::*;
use std::collections::{BTreeMap, BTreeSet};

const TESTS: [&str; 4] = ["a/x.test.ts", "a/y.test.ts", "b/z.test.ts", "top.test.ts"];
const FILES: [&str; 6] = [
    "a/src/m.ts",
    "b/src/n.ts",
    "a/x.test.ts",
    "notes.md",
    "tsconfig.json",
    ".gatekeeper/gates/t.toml",
];
const TEXTS: [&str; 4] = [
    "import { m } from './src/m';",
    "readFileSync('b/src/n.ts');",
    "readdirSync(root);",
    "expect(1).toBe(1);",
];

fn one_of(all: &[&'static str]) -> impl Strategy<Value = String> + use<> {
    prop::sample::select(all.to_vec()).prop_map(str::to_owned)
}

fn tests() -> impl Strategy<Value = BTreeSet<TestFile>> {
    prop::collection::btree_set(one_of(&TESTS).prop_map(TestFile), 0..5)
}

fn change() -> impl Strategy<Value = Change> {
    let kind = [ChangeKind::Added, ChangeKind::Modified, ChangeKind::Deleted];
    let of = |(path, kind)| Change { path, kind };
    (one_of(&FILES), prop::sample::select(kind.to_vec())).prop_map(of)
}

fn glob(text: &str) -> Glob {
    Glob::try_from(text.to_owned()).expect("glob")
}

struct World {
    universe: BTreeSet<TestFile>,
    closure: BTreeSet<TestFile>,
    texts: BTreeMap<TestFile, String>,
    graph: Graph,
}

impl World {
    fn of(universe: BTreeSet<TestFile>, closure: &BTreeSet<TestFile>, texts: &[String]) -> World {
        let each = universe.iter().cloned().zip(texts.iter().cloned());
        World {
            texts: each.collect(),
            graph: Graph {
                projects: ["a", "b"].map(|p| (p.to_owned(), BTreeSet::new())).into(),
            },
            closure: closure.intersection(&universe).cloned().collect(),
            universe,
        }
    }

    fn select(&self, trigger: &Trigger) -> Selection {
        let gate = Select {
            vitest: String::new(),
            always: vec![glob("b/**")],
            full: vec![glob("tsconfig.json")],
        };
        let evidence = Evidence {
            universe: &self.universe,
            closure: &self.closure,
            texts: &self.texts,
            graph: &self.graph,
        };
        select(trigger, &gate, &evidence)
    }

    fn picked(&self, changes: &BTreeSet<Change>) -> Option<BTreeSet<TestFile>> {
        match self.select(&Trigger::Change(changes.clone())) {
            Selection::Files(files) => Some(files.reasons().keys().cloned().collect()),
            Selection::Full(_) => None,
        }
    }
}

proptest! {
    #[test]
    fn prop_a_full_or_config_change_or_no_change_to_read_runs_every_test(
        (universe, closure) in (tests(), tests()),
        texts in prop::collection::vec(one_of(&TEXTS), 4),
        changes in prop::collection::btree_set(change(), 0..4),
    ) {
        let world = World::of(universe, &closure, &texts);
        let whole = world.select(&Trigger::Everything(Widened::Forced));
        prop_assert_eq!(whole, Selection::Full(Full::NotAChange(Widened::Forced)));
        let full = |c: &Change| c.path == "tsconfig.json" || c.path.starts_with(".gatekeeper/");
        let got = world.select(&Trigger::Change(changes.clone()));
        let widened = matches!(got, Selection::Full(Full::File(_)));
        prop_assert_eq!(widened, changes.iter().any(full));
    }

    #[test]
    fn prop_a_selection_is_never_empty_and_drops_no_test_a_rule_matched(
        (universe, closure) in (tests(), tests()),
        texts in prop::collection::vec(one_of(&TEXTS), 4),
        changes in prop::collection::btree_set(change(), 0..4),
    ) {
        let world = World::of(universe, &closure, &texts);
        let Some(picked) = world.picked(&changes) else {
            return Ok(());
        };
        prop_assert!(!picked.is_empty() && picked.is_subset(&world.universe));
        let read = |t: &TestFile| {
            let text = world.texts.get(t).expect("text");
            changes.iter().any(|c| text.contains(&c.path))
        };
        for test in &world.universe {
            let owned = test.0.contains('/');
            let matched = world.closure.contains(test) || !owned || test.0.starts_with("b/");
            prop_assert!(picked.contains(test) || !(matched || read(test)), "{:?}", test);
        }
    }

    #[test]
    fn prop_one_more_changed_file_never_drops_a_test(
        (universe, closure) in (tests(), tests()),
        texts in prop::collection::vec(one_of(&TEXTS), 4),
        changes in prop::collection::btree_set(change(), 1..4),
        more in change(),
    ) {
        let world = World::of(universe, &closure, &texts);
        let mut wider = changes.clone();
        wider.insert(more);
        if let (Some(few), Some(many)) = (world.picked(&changes), world.picked(&wider)) {
            prop_assert!(few.is_subset(&many));
        }
    }
}
