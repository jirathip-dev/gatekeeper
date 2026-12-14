use crate::{Excuses, Glob, Secs};
use serde::de::Error as _;
use serde::{Deserialize, Deserializer};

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

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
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

impl SpeedRule {
    /// The rule's name as `[core.pr_speed] allow` writes it.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            SpeedRule::Release => "release",
            SpeedRule::Toolchain => "toolchain",
            SpeedRule::DocsPaths => "docs-paths",
            SpeedRule::NpmCi => "npm-ci",
            SpeedRule::Coverage => "coverage",
            SpeedRule::MaxBudget => "max-budget",
            SpeedRule::BrowserScope => "browser-scope",
            SpeedRule::PipelineTests => "pipeline-tests",
        }
    }
}
