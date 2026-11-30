use serde::{Deserialize, Serialize};
use std::fmt;

/// A pack of gates: a built-in one, or `local` for the repo's own `.gatekeeper/gates/`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PackId {
    Core,
    Rust,
    Swift,
    Ts,
    Supabase,
    Local,
}

impl PackId {
    pub const BUILT_IN: [PackId; 5] = [
        PackId::Core,
        PackId::Rust,
        PackId::Swift,
        PackId::Ts,
        PackId::Supabase,
    ];

    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            PackId::Core => "core",
            PackId::Rust => "rust",
            PackId::Swift => "swift",
            PackId::Ts => "ts",
            PackId::Supabase => "supabase",
            PackId::Local => "local",
        }
    }

    #[must_use]
    pub fn parse(s: &str) -> Option<PackId> {
        PackId::BUILT_IN
            .into_iter()
            .chain([PackId::Local])
            .find(|p| p.as_str() == s)
    }
}

impl fmt::Display for PackId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// `pack/name`, the name lowercase letters, digits and dashes.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct GateId {
    pub pack: PackId,
    name: String,
}

impl GateId {
    #[must_use]
    pub fn new(pack: PackId, name: &str) -> Option<GateId> {
        is_name(name).then(|| GateId {
            pack,
            name: name.to_owned(),
        })
    }

    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    #[must_use]
    pub fn file_stem(&self) -> String {
        format!("{}-{}", self.pack, self.name)
    }
}

impl TryFrom<String> for GateId {
    type Error = String;

    fn try_from(s: String) -> Result<GateId, String> {
        s.split_once('/')
            .and_then(|(p, n)| GateId::new(PackId::parse(p)?, n))
            .ok_or_else(|| format!("`{s}` is not a gate id (pack/name)"))
    }
}

impl From<GateId> for String {
    fn from(id: GateId) -> String {
        id.to_string()
    }
}

impl fmt::Display for GateId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.pad(&format!("{}/{}", self.pack, self.name))
    }
}

/// A gate's or an upload's name: lowercase letters, digits and dashes.
#[must_use]
pub fn is_name(s: &str) -> bool {
    !s.is_empty()
        && s.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// Whole seconds: a budget.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Secs(pub u32);
