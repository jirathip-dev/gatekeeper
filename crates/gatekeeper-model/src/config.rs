use crate::{
    CacheConfig, CorePack, DocsConfig, DuplicationConfig, GateId, Leg, PackId, ReportConfig,
    RustPack, ScopeConfig, Secs, ShrinkConfig, SurfaceConfig, SwiftPack, TestsConfig, TsPack,
};
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};

/// `.gatekeeper/config.toml`, parsed once at the edge; an unknown key is an error.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    pub packs: BTreeSet<PackId>,
    pub integration: String,
    pub pin: Pin,
    #[serde(default)]
    pub budgets: BTreeMap<GateId, Secs>,
    #[serde(default)]
    pub off: BTreeMap<GateId, String>,
    #[serde(default)]
    pub core: CorePack,
    #[serde(default)]
    pub rust: RustPack,
    #[serde(default)]
    pub scope: Option<ScopeConfig>,
    #[serde(default)]
    pub legs: BTreeMap<String, Leg>,
    pub ts: Option<TsPack>,
    #[serde(default)]
    pub cache: Option<CacheConfig>,
    pub swift: Option<SwiftPack>,
    #[serde(default)]
    pub tools: BTreeMap<String, String>,
    #[serde(default)]
    pub docs: DocsConfig,
    #[serde(default)]
    pub tests: TestsConfig,
    #[serde(default)]
    pub duplication: DuplicationConfig,
    #[serde(default)]
    pub surface: SurfaceConfig,
    #[serde(default)]
    pub shrink: ShrinkConfig,
    #[serde(default)]
    pub report: ReportConfig,
}

/// Which gatekeeper runs: this checkout's build, or a release by version and per-target sha256.
#[derive(Debug, Deserialize)]
#[serde(untagged)]
pub enum Pin {
    Checkout(CheckoutWord),
    Release(ReleasePin),
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CheckoutWord {
    Checkout,
}

#[derive(Debug, Deserialize)]
pub struct ReleasePin {
    pub version: String,
    #[serde(flatten)]
    pub sha256: BTreeMap<String, String>,
}

impl Default for Pin {
    fn default() -> Pin {
        Pin::Checkout(CheckoutWord::Checkout)
    }
}
