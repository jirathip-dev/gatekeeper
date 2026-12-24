use super::plan;
use gatekeeper_model::{
    Change, ChangeKind, Config, Decision, Filter, Gate, GateId, Graph, Host, PackFile, PackId,
    Trigger, Widened,
};
use proptest::prelude::*;
use std::collections::BTreeSet;

const FILES: [&str; 7] = [
    "a/x.rs",
    "a/b/x.rs",
    "c/x.rs",
    "docs/x.md",
    "Cargo.lock",
    ".gatekeeper/config.toml",
    ".github/workflows/ci.yml",
];
const GLOBS: [&str; 6] = [
    "a/**",
    "**/*.md",
    "Cargo.lock",
    ".gatekeeper/**",
    ".github/**",
    "c/x.rs",
];
const NAMES: [&str; 3] = ["docs", "actionlint", "test"];

fn some_of(all: &[&'static str]) -> impl Strategy<Value = Vec<String>> + use<> {
    let max = all.len().min(2);
    let some = prop::sample::subsequence(all.to_vec(), 0..=max);
    some.prop_map(|s| s.into_iter().map(str::to_owned).collect())
}

fn graph() -> impl Strategy<Value = Graph> {
    let needs = prop::collection::btree_set(prop::sample::select(vec!["a", "a/b", "c"]), 0..3);
    let roots = prop::sample::subsequence(vec![".", "a", "a/b", "c"], 0..=4);
    (roots, prop::collection::vec(needs, 4)).prop_map(|(roots, needs)| {
        let owned = |set: BTreeSet<&str>| set.into_iter().map(str::to_owned).collect();
        let each = roots.into_iter().map(str::to_owned);
        Graph {
            projects: each.zip(needs.into_iter().map(owned)).collect(),
        }
    })
}

fn gate(id: &GateId, paths: &[String], projects: &[String]) -> Gate {
    let text = format!(
        "about = \"a\"\nfix = \"f\"\nbudget_secs = 1\nrun = \"true\"\npaths = {paths:?}\nprojects = {projects:?}\n"
    );
    let pack: PackFile = toml::from_str("about = \"a\"\nplatform = \"linux\"\n").expect("pack");
    let file = toml::from_str(&text).expect("gate file");
    Gate::from_file(id.clone(), file, &pack).expect("gate")
}

fn config(ignore: Option<&Vec<String>>) -> Config {
    let scope = ignore.map(|i| format!("[scope]\ngraphs = [\"cargo\"]\nignore = {i:?}\n"));
    let base = "packs = []\nintegration = \"main\"\npin = \"checkout\"\n";
    toml::from_str(&(base.to_owned() + &scope.unwrap_or_default())).expect("config")
}

fn matches(globs: &[String], file: &str) -> bool {
    let glob = |g: &String| gatekeeper_model::Glob::try_from(g.clone()).expect("glob");
    globs.iter().any(|g| glob(g).matches(file))
}

proptest! {
    #[test]
    fn prop_a_gate_whose_record_reads_a_change_runs_unless_every_file_is_ignored(
        graph in graph(),
        (paths, projects) in (some_of(&GLOBS), some_of(&["a", "a/*", "c", "**"])),
        ignore in prop::option::of(some_of(&GLOBS)),
        files in some_of(&FILES),
        (core, name) in (any::<bool>(), prop::sample::select(NAMES.to_vec())),
        everything in prop::bool::weighted(0.1),
    ) {
        let id = GateId::new(if core { PackId::Core } else { PackId::Local }, name).expect("id");
        let of = |f: &String| Change { path: f.clone(), kind: ChangeKind::Modified };
        let trigger = if everything {
            Trigger::Everything(Widened::Forced)
        } else {
            Trigger::Change(files.iter().map(of).collect())
        };
        let filter = Filter { trigger, ..Filter::default() };
        let gates = vec![gate(&id, &paths, &projects)];
        let plan = plan(&config(ignore.as_ref()), gates, &|_| Host::Lane, &graph, &filter);
        let plan = plan.expect("plan");
        let planned = &plan.jobs[0].gates[0];

        let mine: Vec<&String> = graph.projects.keys().filter(|p| matches(&projects, p)).collect();
        let listed = |file: &str| matches(ignore.as_deref().unwrap_or_default(), file);
        let unseen = |file: &str| paths.is_empty() && file.starts_with(".gatekeeper/") && listed(file);
        let covers = |file: &String| {
            if projects.is_empty() {
                return planned.gate.reads(file);
            }
            !unseen(file) && mine.iter().any(|p| {
                let reach = graph.reach(std::slice::from_ref(*p));
                plan.workspace.reads(&planned.gate, &reach, file)
            })
        };
        let free = |file: &String| {
            let owned = graph.owner(file).is_some() && !file.starts_with(".gatekeeper/");
            !owned && listed(file)
        };
        let cheap = core && (name == "docs" || name == "actionlint" && matches(&files, ".github/workflows/ci.yml"));
        let own = !projects.is_empty() && !paths.is_empty() && files.iter().any(|f| planned.gate.reads(f));
        let ignored = !everything && ignore.is_some() && files.iter().all(free) && !cheap && !own;
        let touched = files.iter().any(covers);
        prop_assert!(planned.decision == Decision::Run || !touched || ignored, "{:?}", planned);
    }
}
