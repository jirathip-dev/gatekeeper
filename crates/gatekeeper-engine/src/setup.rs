use crate::{Result, config, packs};
use gatekeeper_model::{Capability, Config, CoverageTool, Gate, PackId};
use serde::Serialize;
use std::path::Path;

/// One thing a repo or this tool lacks, as a `setup --json` line.
#[derive(Debug, Serialize)]
pub struct Gap {
    pub gap: String,
    pub what: String,
    pub fix: String,
    pub scope: Scope,
}

/// `repo`: the repo can turn it on now; `tool`: gatekeeper lacks the support the repo needs.
#[derive(Debug, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Scope {
    Repo,
    Tool,
}

const LANGUAGES: [(&str, Option<PackId>, &[&str]); 7] = [
    ("rust", Some(PackId::Rust), &["Cargo.toml"]),
    ("ts", Some(PackId::Ts), &["package.json"]),
    ("swift", Some(PackId::Swift), &["Package.swift"]),
    ("go", None, &["go.mod"]),
    (
        "python",
        None,
        &["pyproject.toml", "setup.py", "requirements.txt"],
    ),
    ("ruby", None, &["Gemfile"]),
    (
        "jvm",
        None,
        &["pom.xml", "build.gradle", "build.gradle.kts"],
    ),
];

type On = fn(&Config, &[Gate]) -> bool;

const RATCHETS: [(&str, &str); 5] = [
    ("build-time", "build and test time"),
    ("coverage", "line coverage"),
    ("proptest", "property tests"),
    ("mutants", "mutation testing"),
    ("law", "proven invariants"),
];

const RECIPES: [(PackId, &str, On, &str); 6] = [
    (PackId::Rust, "build-time", |_, _| true, ""),
    (
        PackId::Rust,
        "coverage",
        |_, gates| covers(gates, CoverageTool::LlvmCov),
        "add .gatekeeper/gates/coverage.toml: when = \"nightly\", a cargo llvm-cov run writing a JSON summary, and [coverage] tool = \"llvm-cov\" with that summary",
    ),
    (
        PackId::Ts,
        "coverage",
        |_, gates| covers(gates, CoverageTool::Vitest),
        "add .gatekeeper/gates/coverage.toml: when = \"nightly\", a vitest --coverage run writing a JSON summary, and [coverage] tool = \"vitest\" with that summary",
    ),
    (
        PackId::Rust,
        "proptest",
        |config, _| config.rust.proptest.is_some(),
        "add [rust.proptest] paths = [...] to .gatekeeper/config.toml, proptest as a dev-dependency, and property tests whose names hold prop",
    ),
    (
        PackId::Rust,
        "mutants",
        |config, _| config.rust.mutants.is_some(),
        "add [rust.mutants] paths = [...] to .gatekeeper/config.toml; the host's owner runs cargo install cargo-mutants --locked --version 27.1.0",
    ),
    (
        PackId::Rust,
        "law",
        |_, gates| gates.iter().any(|g| g.law.is_some()),
        "add .gatekeeper/gates/law-<name>.toml running {tool:kani} on a #[kani::proof] beside the code, with [law] holds = [the proof's files], on the owner's decision",
    ),
];

fn covers(gates: &[Gate], tool: CoverageTool) -> bool {
    let mut coverage = gates.iter().filter_map(|g| g.coverage.as_ref());
    coverage.any(|c| c.tool == tool)
}

impl Gap {
    fn repo(gap: String, what: String, fix: String) -> Gap {
        Gap {
            gap,
            what,
            fix,
            scope: Scope::Repo,
        }
    }

    fn tool(gap: String, what: String) -> Gap {
        Gap {
            fix: format!("add {gap} to gatekeeper"),
            gap,
            what,
            scope: Scope::Tool,
        }
    }
}

fn pack_fix(pack: PackId) -> String {
    let table = match pack {
        PackId::Ts => " with its [ts] table (projects, install)",
        PackId::Swift => " with its [swift] table (sources, packages or projects)",
        _ => "",
    };
    format!("add \"{pack}\" to packs in .gatekeeper/config.toml{table}")
}

/// # Errors
pub fn gaps(root: &Path) -> Result<Vec<Gap>> {
    if !root.join(config::PATH).is_file() {
        return Ok(Vec::new());
    }
    let config = config::load(root)?;
    let gates = packs::configured(&config, root)?;
    let mut gaps = Vec::new();
    let mut has_app = false;
    for (lang, pack, markers) in LANGUAGES {
        let on = pack.is_some_and(|p| config.packs.contains(&p));
        let marker = markers.iter().find(|m| root.join(m).is_file());
        has_app |= on || marker.is_some();
        match (pack, marker) {
            (None, Some(m)) => gaps.push(Gap::tool(
                format!("{lang}/pack"),
                format!("{m} is here, and gatekeeper has no {lang} pack"),
            )),
            (Some(p), Some(m)) if !on => gaps.push(Gap::repo(
                format!("{lang}/pack"),
                format!("{m} is here, and the {p} pack is off"),
                pack_fix(p),
            )),
            (Some(p), _) if on => {
                for (name, what) in RATCHETS {
                    let gap = format!("{lang}/{name}");
                    match RECIPES.iter().find(|r| (r.0, r.1) == (p, name)) {
                        None => gaps.push(Gap::tool(
                            gap,
                            format!("gatekeeper has no {lang} recipe for {what}"),
                        )),
                        Some((_, _, on, fix)) if !on(&config, &gates) => gaps.push(Gap::repo(
                            gap,
                            format!("{lang} has no {what} set up"),
                            (*fix).to_owned(),
                        )),
                        Some(_) => {}
                    }
                }
            }
            _ => {}
        }
    }
    let mut needs = gates.iter().flat_map(|g| &g.needs);
    if has_app && !needs.any(|n| *n == Capability::QuietHost) {
        gaps.push(Gap::repo(
            "bench".into(),
            "no benchmark gate measures the app's speed".into(),
            "add .gatekeeper/gates/bench.toml: when = \"nightly\", needs = [\"quiet-host\"], running the repo's benchmarks".into(),
        ));
    }
    Ok(gaps)
}
