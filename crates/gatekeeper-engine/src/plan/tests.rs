use super::*;
use crate::testing::gate;
use gatekeeper_model::{Change, ChangeKind, GateId};

fn change(paths: &[&str]) -> Trigger {
    let each = paths.iter().map(|p| Change {
        path: (*p).to_owned(),
        kind: ChangeKind::Modified,
    });
    Trigger::Change(each.collect())
}

fn planned(config: &str, gates: Vec<Gate>, filter: &Filter) -> Result<Plan> {
    let head = "packs = []\nintegration = \"main\"\npin = \"checkout\"\n";
    let config: Config = toml::from_str(&format!("{head}{config}")).expect("config");
    let roots = ["crates/a", "crates/b"].map(|r| (r.to_owned(), BTreeSet::new()));
    let graph = Graph {
        projects: roots.into(),
    };
    plan(&config, gates, &|_| Host::Lane, &graph, filter)
}

fn decisions(config: &str, gates: Vec<Gate>, trigger: Trigger) -> Vec<(String, Decision)> {
    let filter = Filter {
        trigger,
        ..Filter::default()
    };
    let plan = planned(config, gates, &filter).expect("plan");
    let gates = plan.jobs.into_iter().flat_map(|j| j.gates);
    gates.map(|p| (p.gate.id.to_string(), p.decision)).collect()
}

const SCOPE: &str = "[scope]\ngraphs = [\"cargo\"]\nignore = [\"docs/**\", \".github/**\"]\n";

#[test]
fn a_change_of_ignored_files_runs_the_cheap_core_gates_only() {
    let named =
        |ids: &[&str]| -> Vec<Gate> { ids.iter().map(|id| gate(id, "run = \"x\"\n")).collect() };
    let ran = |path: &str| -> Vec<String> {
        let gates = named(&[
            "core/docs",
            "core/actionlint",
            "core/arch",
            "rust/docs",
            "rust/test",
        ]);
        let each = decisions(SCOPE, gates, change(&[path]));
        for (id, d) in &each {
            assert!(
                matches!(d, Decision::Run | Decision::Skip(Skip::IgnoredOnly)),
                "{id}: {d:?}"
            );
        }
        each.into_iter()
            .filter(|(_, d)| *d == Decision::Run)
            .map(|(id, _)| id)
            .collect()
    };
    assert_eq!(ran("docs/a.md"), ["core/docs"]);
    assert_eq!(
        ran(".github/workflows/ci.yml"),
        ["core/docs", "core/actionlint"]
    );
    assert_eq!(ran("crates/a/lib.rs").len(), 5);
}

#[test]
fn a_gate_runs_when_its_paths_or_its_projects_changed() {
    let gates = || {
        vec![
            gate("local/any", "run = \"x\"\n"),
            gate("local/paths", "run = \"x\"\npaths = [\"web/**\"]\n"),
            gate(
                "local/projects",
                "run = \"x {projects}\"\nprojects = [\"crates/a\"]\n",
            ),
        ]
    };
    let told = |config: &str, paths: &[&str]| -> Vec<Decision> {
        decisions(config, gates(), change(paths))
            .into_iter()
            .map(|(_, d)| d)
            .collect()
    };
    let (run, out) = (Decision::Run, Decision::Skip(Skip::OutOfScope));
    let none = Decision::Skip(Skip::NoAffectedProject);
    assert_eq!(told("", &[]), [run.clone(), out.clone(), run.clone()]);
    assert_eq!(
        told("", &["web/a.ts"]),
        [run.clone(), run.clone(), run.clone()]
    );
    assert_eq!(
        told(SCOPE, &["crates/a/lib.rs"]),
        [run.clone(), out.clone(), run.clone()]
    );
    assert_eq!(told(SCOPE, &["crates/b/lib.rs"]), [run, out, none]);
}

const LEGS: &str = "[legs.one]\nplatform = \"linux\"\n[legs.two]\nplatform = \"linux\"\n";

fn legs_and_off(config: &str) -> std::result::Result<usize, String> {
    let gates = vec![
        gate("core/pin", "run = \"x\"\n"),
        gate("core/docs", "run = \"x\"\n"),
        gate("local/a", "run = \"x\"\nleg = \"one\"\n"),
        gate("local/b", "run = \"x\"\nleg = \"two\"\n"),
    ];
    let plan = planned(config, gates, &Filter::default());
    plan.map(|p| p.jobs.len()).map_err(|e| e.0)
}

#[test]
fn a_leg_is_named_as_its_own_and_runs_after_one_that_waits_for_none() {
    let leg = |name: &str, more: &str| format!("[legs.{name}]\nplatform = \"linux\"\n{more}");
    assert_eq!(legs_and_off(&format!("{LEGS}after = \"one\"\n")), Ok(3));
    let named = |n: &str| {
        format!(
            "[legs.{n}]: a leg is named with lowercase letters, digits and dashes, and not after a pack"
        )
    };
    let after = |n: &str, a: &str| {
        format!("[legs.{n}] after = `{a}`: name a leg with gates that itself runs after none")
    };
    let two = leg("two", "after = \"one\"\n");
    let missing = "local/b: leg `two` has no [legs.two] in the config";
    for (config, want) in [
        ([LEGS, &leg("Up", "")].concat(), named("Up")),
        ([LEGS, &leg("rust", "")].concat(), named("rust")),
        (format!("{LEGS}after = \"none\"\n"), after("two", "none")),
        (
            [leg("one", "after = \"local\"\n"), two.clone()].concat(),
            after("one", "local"),
        ),
        (
            [leg("one", "after = \"core\"\n"), two].concat(),
            after("two", "one"),
        ),
        (leg("one", ""), missing.to_owned()),
    ] {
        assert_eq!(legs_and_off(&config), Err(want), "{config}");
    }
}

#[test]
fn a_gate_is_off_with_a_reason_and_only_one_there_is() {
    let off = |id: &str, why: &str| legs_and_off(&format!("{LEGS}[off]\n\"{id}\" = \"{why}\"\n"));
    assert_eq!(off("core/docs", "slow"), Ok(3));
    for (id, why, want) in [
        ("core/docs", " ", "[off] `core/docs` needs a reason"),
        (
            "core/pin",
            "why",
            "[off] `core/pin` guards the pin and stays on",
        ),
        (
            "rust/pin",
            "why",
            "[off] names `rust/pin`, which no configured pack has",
        ),
    ] {
        assert_eq!(off(id, why), Err(want.to_owned()), "{id}");
    }
}

#[test]
fn a_select_gate_needs_ts_and_scope() {
    let select = "run = \"x {files}\"\n[select]\nvitest = \"v\"\nfull = []\n";
    let ts = "[ts]\nprojects = [\".\"]\ninstall = \"true\"\n";
    for (config, fits) in [
        (String::new(), false),
        (ts.to_owned(), false),
        (SCOPE.to_owned(), false),
        ([ts, SCOPE].concat(), true),
    ] {
        let got = planned(&config, vec![gate("ts/unit", select)], &Filter::default());
        assert_eq!(got.is_ok(), fits, "{config}");
    }
}

#[test]
fn a_filter_names_a_pack_a_gate_or_a_leg_there_is() {
    let told = |filter: &Filter| {
        planned("", vec![gate("core/docs", "run = \"x\"\n")], filter)
            .map(|p| p.jobs.len())
            .map_err(|e| e.0)
    };
    let id = |s: &str| Some(s.to_owned().try_into().expect("id"));
    let by = |packs: &[PackId], gate: Option<GateId>, leg: Option<&str>| Filter {
        packs: packs.iter().copied().collect(),
        gate,
        leg: leg.map(str::to_owned),
        ..Filter::default()
    };
    assert_eq!(
        told(&by(&[PackId::Core], id("core/docs"), Some("core"))),
        Ok(1)
    );
    let pack = "--pack rust: not a configured pack with gates";
    assert_eq!(told(&by(&[PackId::Rust], None, None)), Err(pack.to_owned()));
    assert_eq!(
        told(&by(&[], id("core/x"), None)),
        Err("--gate core/x: no such gate".to_owned())
    );
    assert_eq!(
        told(&by(&[], None, Some("x"))),
        Err("--leg x: no gate runs in it".to_owned())
    );
}

#[test]
fn an_unsharded_gate_of_a_sharded_leg_runs_in_the_first_shard_only() {
    let gates = vec![
        gate("local/all", "run = \"x\"\nshards = 3\n"),
        gate("local/one", "run = \"x\"\n"),
    ];
    let plan = planned("", gates, &Filter::default()).expect("plan");
    let each: Vec<usize> = plan.jobs.iter().map(|j| j.gates.len()).collect();
    assert_eq!(each, [2, 1, 1]);
}

#[test]
fn a_budget_of_the_config_is_its_own_gate_s() {
    let gates = || {
        vec![
            gate("core/arch", "run = \"x\"\n"),
            gate("core/docs", "run = \"x\"\n"),
        ]
    };
    let told = |config: &str| {
        let plan = planned(config, gates(), &Filter::default()).map_err(|e| e.0)?;
        let gates = plan.jobs.into_iter().flat_map(|j| j.gates);
        Ok(gates.map(|p| p.gate.budget.0).collect::<Vec<_>>())
    };
    assert_eq!(told("[budgets]\n\"core/docs\" = 7\n"), Ok(vec![60, 7]));
    let want = "[budgets] names `core/x`, which no configured pack has".to_owned();
    assert_eq!(told("[budgets]\n\"core/x\" = 7\n"), Err(want));
}

#[test]
fn one_shard_of_a_leg_runs_alone_and_only_as_the_leg_splits() {
    let told = |shard: &str| {
        let filter = Filter {
            shard: Some(Shard::try_from(shard.to_owned()).expect("shard")),
            ..Filter::default()
        };
        let gates = vec![gate("local/all", "run = \"x\"\nshards = 3\n")];
        let plan = planned("", gates, &filter).map_err(|e| e.0)?;
        let jobs = plan.jobs.iter().map(|j| j.shard.to_string());
        Ok(jobs.collect::<Vec<_>>())
    };
    assert_eq!(told("2/3"), Ok(vec!["2/3".to_owned()]));
    let want = "--shard 1/2: leg local splits into 3 here".to_owned();
    assert_eq!(told("1/2"), Err(want));
}
