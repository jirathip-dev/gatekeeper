use crate::{Excuses, Glob, Secs};
use serde::de::Error as _;
use serde::{Deserialize, Deserializer, Serialize};
use std::fmt;

#[derive(Clone, Debug, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct RustPack {
    pub manifest: String,
    pub unsafe_crates: Vec<String>,
    pub exported: Excuses,
    pub own_process: Excuses,
    #[serde(rename = "machete-ignored")]
    pub machete_ignored: Excuses,
    #[serde(deserialize_with = "reason")]
    pub full_dev_debug: Option<String>,
    pub proptest: Option<Proptest>,
    pub fuzz: Option<RustFuzz>,
    pub mutants: Option<RustMutants>,
}

/// `[rust.proptest]`: the paths whose change runs the PR tier's property tests, and each tier's case cap.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Proptest {
    pub paths: Vec<Glob>,
    #[serde(default = "pr_cases")]
    pub cases: u32,
    #[serde(default = "nightly_cases")]
    pub nightly_cases: u32,
}

impl Default for Proptest {
    fn default() -> Self {
        Proptest {
            paths: Vec::new(),
            cases: pr_cases(),
            nightly_cases: nightly_cases(),
        }
    }
}

fn pr_cases() -> u32 {
    256
}

fn nightly_cases() -> u32 {
    10_000
}

/// `[rust.fuzz]`: turns the nightly cargo-fuzz recipe on; absent, `rust/fuzz` is off.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RustFuzz {
    #[serde(default = "fuzz_dir")]
    pub dir: String,
    #[serde(default)]
    pub targets: Vec<String>,
    #[serde(default = "five_minutes")]
    pub cap_secs: Secs,
}

fn fuzz_dir() -> String {
    "fuzz".into()
}

fn five_minutes() -> Secs {
    Secs(300)
}

/// `[rust.mutants]`: turns the weekly cargo-mutants recipe on; absent, `rust/mutants` is off.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RustMutants {
    pub paths: Vec<Glob>,
    #[serde(default = "forty_five_minutes")]
    pub cap_secs: Secs,
}

fn forty_five_minutes() -> Secs {
    Secs(2700)
}

fn reason<'de, D: Deserializer<'de>>(d: D) -> Result<Option<String>, D::Error> {
    let why = String::deserialize(d)?;
    if why.trim().is_empty() {
        return Err(D::Error::custom("`full_dev_debug` needs a reason"));
    }
    Ok(Some(why))
}

impl Default for RustPack {
    fn default() -> Self {
        RustPack {
            manifest: "Cargo.toml".into(),
            unsafe_crates: Vec::new(),
            exported: Excuses::default(),
            own_process: Excuses::default(),
            machete_ignored: Excuses::default(),
            full_dev_debug: None,
            proptest: None,
            fuzz: None,
            mutants: None,
        }
    }
}

/// `[ts]`: the folders `tsc -p` checks and oxlint lints, and the command that installs their dependencies.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TsPack {
    pub projects: Vec<String>,
    pub install: String,
}

/// `[swift]`: the packages and Xcode projects that build strict, the folders anti-slop lints and the token lint reads, the extra rules on.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SwiftPack {
    #[serde(default)]
    pub packages: Vec<String>,
    #[serde(default)]
    pub projects: Vec<XcodeProject>,
    pub sources: Vec<String>,
    #[serde(default)]
    pub tokens: Vec<String>,
    #[serde(default)]
    pub extra: Vec<String>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct XcodeProject {
    pub path: String,
    pub scheme: String,
    #[serde(default)]
    pub destination: Option<String>,
}

/// `[core]`: settings of the core pack's gates.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct CorePack {
    pub pr_speed: PrSpeed,
}

/// `[core.pr_speed]`: the PR-head gates exempt from one `core/pr-speed` rule, each with its reason.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct PrSpeed {
    pub allow: Vec<SpeedExemption>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SpeedExemption {
    pub gate: String,
    pub rule: SpeedRule,
    pub why: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SpeedRule {
    Release,
    Toolchain,
    DocsPaths,
    NpmCi,
    Coverage,
    MaxBudget,
    BrowserScope,
    PipelineTests,
}

impl fmt::Display for SpeedRule {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.serialize(f)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde::de::value::{Error, MapDeserializer};

    fn read<'de, T: Deserialize<'de>>(key: &'de str, value: &'de str) -> Result<T, Error> {
        T::deserialize(MapDeserializer::new([(key, value)].into_iter()))
    }

    #[test]
    fn each_rust_recipe_has_its_defaults() {
        let paths = [("paths", vec!["src/**"])];
        let mutants = RustMutants::deserialize(MapDeserializer::<_, Error>::new(paths.into_iter()));
        assert_eq!(mutants.expect("mutants").cap_secs, Secs(2700));
        let fuzz: RustFuzz = read("dir", "fuzzing").expect("fuzz");
        assert_eq!((fuzz.dir.as_str(), fuzz.cap_secs), ("fuzzing", Secs(300)));
        assert_eq!(fuzz_dir(), "fuzz");
        let p = Proptest::default();
        assert_eq!((p.paths, p.cases, p.nightly_cases), (vec![], 256, 10_000));
        assert_eq!(RustPack::default().manifest, "Cargo.toml");
    }

    #[test]
    fn full_dev_debug_needs_a_reason() {
        let why: RustPack = read("full_dev_debug", "a debugger").expect("reason");
        assert_eq!(why.full_dev_debug.as_deref(), Some("a debugger"));
        let err = read::<RustPack>("full_dev_debug", " ").expect_err("empty");
        assert_eq!(err.to_string(), "`full_dev_debug` needs a reason");
    }

    #[test]
    fn a_speed_rule_reads_back_from_its_name() {
        for (rule, name) in [
            (SpeedRule::Release, "release"),
            (SpeedRule::Toolchain, "toolchain"),
            (SpeedRule::DocsPaths, "docs-paths"),
            (SpeedRule::NpmCi, "npm-ci"),
            (SpeedRule::Coverage, "coverage"),
            (SpeedRule::MaxBudget, "max-budget"),
            (SpeedRule::BrowserScope, "browser-scope"),
            (SpeedRule::PipelineTests, "pipeline-tests"),
        ] {
            assert_eq!(rule.to_string(), name);
        }
    }
}
