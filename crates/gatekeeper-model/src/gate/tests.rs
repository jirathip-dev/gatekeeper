use super::*;
use crate::{CoverageTool, PackId, Runner};
use std::num::NonZeroU32;

pub(crate) fn file(run: &str) -> GateFile {
    GateFile {
        about: "about".into(),
        fix: "fix".into(),
        budget_secs: Secs(5),
        platform: None,
        needs: BTreeSet::new(),
        setup: BTreeSet::new(),
        run: Some(run.into()),
        step: Vec::new(),
        paths: Vec::new(),
        projects: Vec::new(),
        leg: None,
        shards: Shards::default(),
        upload: Vec::new(),
        rule: Vec::new(),
        versions: Vec::new(),
        cache: true,
        select: None,
        coverage: None,
        timed: None,
        when: When::Always,
        weekday: None,
        law: None,
    }
}

pub(crate) fn globs(all: &[&str]) -> Vec<Glob> {
    let each = all.iter().map(|g| Glob::try_from((*g).to_owned()));
    each.collect::<Result<_, _>>().expect("globs")
}

pub(crate) fn gate(file: GateFile) -> Result<Gate, &'static str> {
    let pack = PackFile {
        about: "pack".into(),
        platform: Platform::Linux,
        setup: BTreeSet::from([Toolchain::Rust]),
    };
    let id = GateId::new(PackId::Rust, "unit").expect("id");
    Gate::from_file(id, file, &pack)
}

fn refused(file: GateFile, want: &str) {
    let err = gate(file).expect_err(want);
    assert!(err.contains(want), "{err}");
}

fn select() -> Select {
    Select {
        vitest: "web".into(),
        always: Vec::new(),
        full: Vec::new(),
    }
}

fn timed() -> Timed {
    Timed {
        runner: Runner::Nextest,
        junit: "junit.xml".into(),
        root: ".".into(),
    }
}

fn two() -> Shards {
    Shards(NonZeroU32::MIN.saturating_add(1))
}

fn step() -> Step {
    Step::Run { run: "true".into() }
}

#[test]
fn a_gate_file_becomes_a_gate_on_its_packs_platform_leg_and_toolchains() {
    let mut f = file("true");
    f.setup = BTreeSet::from([Toolchain::Node]);
    let g = gate(f).expect("gate");
    assert_eq!((g.leg.as_str(), g.platform), ("rust", Platform::Linux));
    assert_eq!(g.setup, BTreeSet::from([Toolchain::Rust, Toolchain::Node]));
    assert_eq!(g.steps, [step()]);
    assert!(g.cache);
    let mut f = file("true");
    (f.run, f.step) = (None, vec![step(), step()]);
    assert_eq!(gate(f).expect("steps").steps.len(), 2);
    let mut f = file("true");
    f.cache = false;
    assert!(!gate(f).expect("uncached").cache);
}

#[test]
fn a_gate_gives_a_run_line_or_steps_and_not_both_or_neither() {
    let mut both = file("true");
    both.step = vec![step()];
    let mut neither = file("true");
    neither.run = None;
    refused(both, "give `run` or `[[step]]`, not both");
    refused(neither, "give `run` or `[[step]]`, not both");
}

#[test]
fn a_select_gate_is_refused_without_its_files_or_with_steps_projects_or_untimed_shards() {
    let with = |run: &str, change: &dyn Fn(&mut GateFile)| {
        let mut f = file(run);
        f.select = Some(select());
        change(&mut f);
        f
    };
    refused(with("vitest", &|_| ()), "[select] needs `{files}`");
    let steps = with("v {files}", &|f| f.step = vec![step()]);
    refused(steps, "[select] runs one");
    let projects = with("v {files}", &|f| f.projects = globs(&["web/*"]));
    refused(projects, "[select] or `projects`");
    let untimed = with("v {files}", &|f| f.shards = two());
    refused(untimed, "needs `{report}`");
    gate(with("v {files}", &|_| ())).expect("one job");
    gate(with("v {files} {report}", &|f| f.shards = two())).expect("sharded");
}

#[test]
fn a_timed_gate_is_refused_without_its_rerun_place_or_with_steps_or_at_night() {
    let with = |run: &str, change: &dyn Fn(&mut GateFile)| {
        let mut f = file(run);
        f.timed = Some(timed());
        change(&mut f);
        f
    };
    refused(with("nextest", &|_| ()), "[timed] needs `{only}`");
    let vitest = |f: &mut GateFile| f.timed.as_mut().expect("timed").runner = Runner::Vitest;
    refused(with("v {only}", &vitest), "needs `{junit}`");
    gate(with("v {junit} {only}", &vitest)).expect("its own report");
    let steps = with("n {only}", &|f| f.step = vec![step()]);
    refused(steps, "[timed] runs one");
    let nightly = with("n {only}", &|f| f.when = When::Nightly);
    refused(nightly, "give it no [timed]");
    gate(with("n {only}", &|_| ())).expect("timed");
    gate(with("v {files}", &|f| f.select = Some(select()))).expect("reruns its files");
}

#[test]
fn a_coverage_gate_is_one_uncached_job_that_runs_in_ci_only() {
    let with = |shards, needs: &[Capability]| {
        let mut f = file("cov");
        f.coverage = Some(Coverage {
            tool: CoverageTool::LlvmCov,
            summary: "cov.json".into(),
        });
        (f.shards, f.needs) = (shards, needs.iter().copied().collect());
        f
    };
    refused(with(two(), &[Capability::Coverage]), "runs as one job");
    refused(with(Shards::default(), &[]), "needs = [\"coverage\"]");
    let g = gate(with(Shards::default(), &[Capability::Coverage])).expect("coverage");
    assert!(!g.cache);
    let mut sharded = file("true");
    sharded.shards = two();
    gate(sharded).expect("shards without coverage");
}

#[test]
fn a_weekday_needs_a_nightly_gate() {
    let with = |weekday, when| {
        let mut f = file("true");
        (f.weekday, f.when) = (weekday, when);
        f
    };
    let sunday = Some(Weekday::Sunday);
    refused(with(sunday, When::Always), "`weekday` narrows a nightly");
    gate(with(sunday, When::Nightly)).expect("weekly");
    gate(with(None, When::Nightly)).expect("nightly");
}

#[test]
fn a_run_line_that_reads_the_ci_variables_is_refused_and_a_longer_name_is_not() {
    for run in [
        "[ $CI ]",
        "x ${CI:-}",
        "test \"$CI\"",
        "$GITHUB_ACTIONS",
        "${GITHUB_ACTIONS}",
        "$CI_A $CI",
    ] {
        refused(file(run), "reads `CI`");
        let mut f = file("true");
        (f.run, f.step) = (None, vec![Step::Run { run: run.into() }]);
        refused(f, "reads `CI`");
    }
    for run in ["$CI_HOME", "$CI2", "$CIRCLE", "CI", "$CI_A $CI_B"] {
        gate(file(run)).expect(run);
    }
}

#[test]
fn a_gate_reads_its_paths_and_the_config_and_with_no_paths_everything() {
    let mut f = file("true");
    f.paths = globs(&["ci/**"]);
    let g = gate(f).expect("scoped");
    assert!(g.reads("ci/a.sh") && g.reads(".gatekeeper/config.toml"));
    assert!(!g.reads("src/a.rs"));
    let ignore = globs(&["docs/**", "ci/**"]);
    assert!(g.widens("ci/a.sh", &ignore) && !g.widens("src/a.rs", &ignore));
    let g = gate(file("true")).expect("unscoped");
    assert!(g.reads("src/a.rs"));
    assert!(g.widens("src/a.rs", &ignore) && !g.widens("docs/a.md", &ignore));
}

#[test]
fn a_platform_a_toolchain_and_a_capability_say_what_they_are() {
    let runners = [Platform::Any, Platform::Linux, Platform::Macos].map(Platform::runner);
    assert_eq!(runners, ["linux", "linux", "macos"]);
    let probes = [Toolchain::Rust, Toolchain::Node].map(Toolchain::probe);
    assert_eq!(probes, ["rustc -Vv", "node --version"]);
    for (needs, ci_only, text) in [
        (Capability::Containers, true, "containers"),
        (Capability::PrivateNames, false, "the private-names list"),
        (
            Capability::Coverage,
            true,
            "the integration branch's coverage",
        ),
        (Capability::QuietHost, true, "a quiet host"),
    ] {
        assert_eq!(
            (needs.ci_only(), needs.to_string().as_str()),
            (ci_only, text)
        );
    }
    assert!(yes());
}
