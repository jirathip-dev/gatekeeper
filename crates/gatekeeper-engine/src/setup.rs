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

#[derive(Clone, Copy)]
enum Ratchet {
    BuildTime,
    Coverage,
    Proptest,
    Mutants,
    Law,
}

impl Ratchet {
    const ALL: [Ratchet; 5] = [
        Ratchet::BuildTime,
        Ratchet::Coverage,
        Ratchet::Proptest,
        Ratchet::Mutants,
        Ratchet::Law,
    ];

    fn name(self) -> &'static str {
        match self {
            Ratchet::BuildTime => "build-time",
            Ratchet::Coverage => "coverage",
            Ratchet::Proptest => "proptest",
            Ratchet::Mutants => "mutants",
            Ratchet::Law => "law",
        }
    }

    fn what(self) -> &'static str {
        match self {
            Ratchet::BuildTime => "build and test time",
            Ratchet::Coverage => "line coverage",
            Ratchet::Proptest => "property tests",
            Ratchet::Mutants => "mutation testing",
            Ratchet::Law => "proven invariants",
        }
    }

    fn recipe(self, pack: PackId) -> Option<Recipe> {
        match (pack, self) {
            (PackId::Rust, Ratchet::BuildTime) => Some(Recipe::BuiltIn),
            (PackId::Rust, Ratchet::Coverage) => Some(Recipe::Coverage(CoverageTool::LlvmCov)),
            (PackId::Ts, Ratchet::Coverage) => Some(Recipe::Coverage(CoverageTool::Vitest)),
            (PackId::Rust, Ratchet::Proptest) => Some(Recipe::Proptest),
            (PackId::Rust, Ratchet::Mutants) => Some(Recipe::Mutants),
            (PackId::Rust, Ratchet::Law) => Some(Recipe::Law),
            _ => None,
        }
    }
}

enum Recipe {
    BuiltIn,
    Coverage(CoverageTool),
    Proptest,
    Mutants,
    Law,
}

impl Recipe {
    fn on(&self, config: &Config, gates: &[Gate]) -> bool {
        match self {
            Recipe::BuiltIn => true,
            Recipe::Coverage(tool) => gates
                .iter()
                .any(|g| g.coverage.as_ref().is_some_and(|c| c.tool == *tool)),
            Recipe::Proptest => config.rust.proptest.is_some(),
            Recipe::Mutants => config.rust.mutants.is_some(),
            Recipe::Law => gates.iter().any(|g| g.law.is_some()),
        }
    }

    fn fix(&self) -> &'static str {
        match self {
            Recipe::BuiltIn => "",
            Recipe::Coverage(CoverageTool::LlvmCov) => {
                "add .gatekeeper/gates/coverage.toml: when = \"nightly\", a cargo llvm-cov run writing a JSON summary, and [coverage] tool = \"llvm-cov\" with that summary"
            }
            Recipe::Coverage(CoverageTool::Vitest) => {
                "add .gatekeeper/gates/coverage.toml: when = \"nightly\", a vitest --coverage run writing a JSON summary, and [coverage] tool = \"vitest\" with that summary"
            }
            Recipe::Proptest => {
                "add [rust.proptest] paths = [...] to .gatekeeper/config.toml, proptest as a dev-dependency, and property tests whose names hold prop"
            }
            Recipe::Mutants => {
                "add [rust.mutants] paths = [...] to .gatekeeper/config.toml; the host's owner runs cargo install cargo-mutants --locked --version 27.1.0"
            }
            Recipe::Law => {
                "add .gatekeeper/gates/law-<name>.toml running {tool:kani} on a #[kani::proof] beside the code, with [law] holds = [the proof's files], on the owner's decision"
            }
        }
    }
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
                for r in Ratchet::ALL {
                    let gap = format!("{lang}/{}", r.name());
                    match r.recipe(p) {
                        None => gaps.push(Gap::tool(
                            gap,
                            format!("gatekeeper has no {lang} recipe for {}", r.what()),
                        )),
                        Some(recipe) if !recipe.on(&config, &gates) => gaps.push(Gap::repo(
                            gap,
                            format!("{lang} has no {} set up", r.what()),
                            recipe.fix().to_owned(),
                        )),
                        Some(_) => {}
                    }
                }
            }
            _ => {}
        }
    }
    if has_app
        && !gates
            .iter()
            .any(|g| g.needs.contains(&Capability::QuietHost))
    {
        gaps.push(Gap::repo(
            "bench".into(),
            "no benchmark gate measures the app's speed".into(),
            "add .gatekeeper/gates/bench.toml: when = \"nightly\", needs = [\"quiet-host\"], running the repo's benchmarks".into(),
        ));
    }
    Ok(gaps)
}
