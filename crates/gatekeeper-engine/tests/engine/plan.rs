use gatekeeper_engine::run::{self, RunCtx};
use gatekeeper_engine::{ci, config, plan};
use gatekeeper_model::{
    Change, ChangeKind, Config, Date, Decision, Filter, GateId, Host, Skip, Trigger, Weekday, When,
    job_label,
};
use serde::Deserialize;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::shell::Shell;

#[derive(Deserialize)]
struct Expect {
    host: Host,
    leg: Option<String>,
    #[serde(default)]
    after_reports: bool,
    jobs: Vec<String>,
    #[serde(default)]
    outcomes: BTreeMap<String, String>,
    #[serde(default)]
    logs: BTreeMap<String, String>,
    done: Option<Vec<String>>,
}

fn repo(case: &Path, name: &str) -> PathBuf {
    let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("plan")
        .join(name);
    if root.exists() {
        fs::remove_dir_all(&root).expect("clean");
    }
    fs::create_dir_all(root.join(".gatekeeper/gates")).expect("gates dir");
    fs::copy(
        case.join("config.toml"),
        root.join(".gatekeeper/config.toml"),
    )
    .expect("config");
    for entry in fs::read_dir(case.join("gates")).expect("gates") {
        let path = entry.expect("entry").path();
        let to = root
            .join(".gatekeeper/gates")
            .join(path.file_name().expect("name"));
        fs::copy(&path, to).expect("gate");
    }
    root
}

fn ctx(root: &Path, case: &Path, expect: &Expect) -> RunCtx {
    let mut cx = RunCtx::lane(root, &root.join("cache"));
    cx.programs = Arc::new(Shell::default());
    cx.host = expect.host;
    cx.after_reports = expect.after_reports.then(|| case.join("reports"));
    cx
}

fn run_case(case: &Path) {
    let name = case.file_name().expect("name").to_string_lossy();
    let root = repo(case, &name);
    let text = fs::read_to_string(case.join("expect.toml")).expect("expect");
    let expect: Expect = toml::from_str(&text).expect("expect toml");
    let text = fs::read_to_string(case.join("config.toml")).expect("config");
    let config: Config = toml::from_str(&text).expect("config toml");
    let filter = Filter {
        leg: expect.leg.clone(),
        ..Filter::default()
    };
    let plan = plan::repo(&config, &root, &|_| expect.host, &filter).expect("plan");
    let jobs: Vec<String> = plan
        .jobs
        .iter()
        .map(|j| job_label(&j.leg, j.shard))
        .collect();
    assert_eq!(jobs, expect.jobs, "{name}");
    if let Some(done) = &expect.done {
        let (_, problems) = ci::done(&plan, &case.join("reports"), (None, None)).expect("done");
        assert_eq!(problems.len(), done.len(), "{name}: {problems:?}");
        for (got, want) in problems.iter().zip(done) {
            assert!(got.starts_with(want.as_str()), "{name}: {got}");
        }
    }
    if expect.outcomes.is_empty() {
        return;
    }
    let cx = ctx(&root, case, &expect);
    let report = run::run(&plan, &cx, &mut |_, _| {}).expect("run");
    let got: BTreeMap<String, String> = report
        .jobs
        .iter()
        .flat_map(|j| &j.gates)
        .map(|g| (g.id.to_string(), g.outcome.word().to_owned()))
        .collect();
    assert_eq!(got, expect.outcomes, "{name}");
    for (gate, line) in &expect.logs {
        let log = format!("target/gatekeeper/{}.log", gate.replace('/', "-"));
        let text = fs::read_to_string(root.join(log)).expect("log");
        assert!(
            text.contains(line.as_str()),
            "{name}: {gate} log lacks `{line}`:\n{text}"
        );
    }
}

#[test]
fn each_shards_and_legs_case_plans_and_runs_as_its_folder_expects() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/plan");
    let mut seen = 0;
    for entry in fs::read_dir(&dir).expect("tests/plan") {
        run_case(&entry.expect("entry").path());
        seen += 1;
    }
    assert_eq!(seen, 16);
}

#[test]
fn each_committed_seed_file_of_the_props_is_where_proptest_looks_for_it() {
    let engine = Path::new(env!("CARGO_MANIFEST_DIR"));
    let looked = engine.join("proptest-regressions/../tests/props");
    let mut seen = 0;
    for entry in fs::read_dir(engine.join("tests/props")).expect("tests/props") {
        let name = entry.expect("entry").file_name();
        if Path::new(&name).extension().is_some_and(|e| e == "txt") {
            assert!(looked.join(&name).is_file(), "{}", name.display());
            seen += 1;
        }
    }
    assert!(seen > 0, "no committed seeds");
}

const RUST: &str = "packs = [\"rust\"]\nintegration = \"main\"\npin = \"checkout\"\n";

fn proptest_decisions(
    name: &str,
    extra: &str,
    when: When,
    changed: &[&str],
) -> BTreeMap<String, Decision> {
    let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("plan-proptest")
        .join(name);
    fs::create_dir_all(root.join(".gatekeeper")).expect("dir");
    fs::write(root.join(config::PATH), format!("{RUST}{extra}")).expect("config");
    let config = config::load(&root).expect("load");
    let modified = |path: &&str| Change {
        path: (*path).to_owned(),
        kind: ChangeKind::Modified,
    };
    let trigger = if changed.is_empty() {
        Trigger::default()
    } else {
        Trigger::Change(changed.iter().map(modified).collect())
    };
    let filter = Filter {
        trigger,
        when,
        ..Filter::default()
    };
    let plan = plan::repo(&config, &root, &|_| Host::Lane, &filter).expect("plan");
    let planned = plan.jobs.iter().flat_map(|j| &j.gates);
    let ours = planned.filter(|p| p.gate.id.name().starts_with("proptest"));
    ours.map(|p| (p.gate.id.to_string(), p.decision.clone()))
        .collect()
}

#[test]
fn the_proptest_recipe_runs_only_under_its_table_and_on_its_paths() {
    let on = "[rust.proptest]\npaths = [\"crates/core/**\"]\n";
    let core = &["crates/core/src/lib.rs"][..];
    assert!(proptest_decisions("off", "", When::Always, core).is_empty());
    let pr = proptest_decisions("touched", on, When::Always, core);
    assert_eq!(pr["rust/proptest"], Decision::Run);
    assert_eq!(pr["rust/proptest-nightly"], Decision::Skip(Skip::Nightly));
    let cli = &["crates/cli/src/main.rs"][..];
    let elsewhere = proptest_decisions("elsewhere", on, When::Always, cli);
    assert_eq!(elsewhere["rust/proptest"], Decision::Skip(Skip::OutOfScope));
    let nightly = proptest_decisions("nightly", on, When::Nightly, &[]);
    assert_eq!(nightly["rust/proptest-nightly"], Decision::Run);
    assert_eq!(nightly["rust/proptest"], Decision::Skip(Skip::NotNightly));
}

#[test]
fn a_proptest_table_without_paths_is_refused() {
    let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("plan-proptest/no-paths");
    fs::create_dir_all(root.join(".gatekeeper")).expect("dir");
    let text = format!("{RUST}[rust.proptest]\npaths = []\n");
    fs::write(root.join(config::PATH), text).expect("config");
    let err = config::load(&root).expect_err("refused").to_string();
    assert!(err.contains("[rust.proptest] names its paths"), "{err}");
}

fn mutants_decision(name: &str, when: When, day: &str, gate: Option<&str>) -> Decision {
    let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("plan-mutants")
        .join(name);
    fs::create_dir_all(root.join(".gatekeeper")).expect("dir");
    let on = "[rust.mutants]\npaths = [\"src/**\"]\n";
    fs::write(root.join(config::PATH), format!("{RUST}{on}")).expect("config");
    let config = config::load(&root).expect("load");
    let filter = Filter {
        when,
        today: Some(day.parse().expect("day")),
        gate: gate.map(|g| GateId::try_from(g.to_owned()).expect("id")),
        ..Filter::default()
    };
    let plan = plan::repo(&config, &root, &|_| Host::Lane, &filter).expect("plan");
    let mut planned = plan.jobs.iter().flat_map(|j| &j.gates);
    let ours = planned.find(|p| p.gate.id.to_string() == "rust/mutants");
    ours.expect("rust/mutants planned").decision.clone()
}

#[test]
fn the_weekly_mutants_gate_runs_on_sunday_nightlies_or_when_named() {
    let sunday: Date = "2026-12-13".parse().expect("day");
    assert_eq!(sunday.weekday(), Weekday::Sunday);
    assert_eq!(sunday.plus(1).weekday(), Weekday::Monday);
    let run = |name, when, day, gate| mutants_decision(name, when, day, gate);
    assert_eq!(
        run("sunday", When::Nightly, "2026-12-13", None),
        Decision::Run
    );
    assert_eq!(
        run("monday", When::Nightly, "2026-12-14", None),
        Decision::Skip(Skip::NotItsDay(Weekday::Sunday))
    );
    let named = run("named", When::Nightly, "2026-12-14", Some("rust/mutants"));
    assert_eq!(named, Decision::Run);
    assert_eq!(
        run("pr", When::Always, "2026-12-13", None),
        Decision::Skip(Skip::Nightly)
    );
}

#[test]
fn a_weekday_on_a_gate_that_is_not_nightly_is_refused() {
    let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("plan-mutants/weekday-always");
    fs::create_dir_all(root.join(".gatekeeper/gates")).expect("dir");
    let config = "packs = []\nintegration = \"main\"\npin = \"checkout\"\n";
    fs::write(root.join(config::PATH), config).expect("config");
    let gate =
        "about = \"a\"\nfix = \"f\"\nbudget_secs = 5\nweekday = \"sunday\"\nrun = \"true\"\n";
    fs::write(root.join(".gatekeeper/gates/weekly.toml"), gate).expect("gate");
    let config = config::load(&root).expect("load");
    let err = plan::repo(&config, &root, &|_| Host::Lane, &Filter::default()).expect_err("refused");
    assert!(
        err.to_string().contains("`weekday` narrows a nightly gate"),
        "{err}"
    );
}

#[test]
fn an_ignored_only_change_runs_a_projects_gate_only_when_its_paths_list_the_file() {
    let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("plan-ignored-only");
    fs::create_dir_all(root.join(".gatekeeper/gates")).expect("dir");
    fs::create_dir_all(root.join("pkgs/a")).expect("pkg");
    let config = "packs = []\nintegration = \"main\"\npin = \"checkout\"\n[scope]\ngraphs = [\"pnpm\"]\nignore = [\"docs/**\"]\n";
    fs::write(root.join(config::PATH), config).expect("config");
    fs::write(
        root.join("pnpm-workspace.yaml"),
        "packages:\n  - 'pkgs/*'\n",
    )
    .expect("ws");
    fs::write(root.join("pkgs/a/package.json"), "{\"name\": \"a\"}").expect("manifest");
    let gate = "about = \"a\"\nfix = \"f\"\nbudget_secs = 5\nprojects = [\"pkgs/*\"]\npaths = [\"docs/api/**\"]\nrun = \"true\"\n";
    fs::write(root.join(".gatekeeper/gates/build.toml"), gate).expect("gate");
    let config = config::load(&root).expect("load");
    let planned = |path: &str| {
        let change = Change {
            path: path.to_owned(),
            kind: ChangeKind::Modified,
        };
        let filter = Filter {
            trigger: Trigger::Change([change].into()),
            ..Filter::default()
        };
        let plan = plan::repo(&config, &root, &|_| Host::Lane, &filter).expect("plan");
        let gate = &plan.jobs[0].gates[0];
        (gate.decision.clone(), gate.projects.clone())
    };
    assert_eq!(
        planned("docs/guide.md"),
        (Decision::Skip(Skip::IgnoredOnly), vec![])
    );
    assert_eq!(
        planned("docs/api/spec.md"),
        (Decision::Run, vec!["pkgs/a".to_owned()])
    );
}
