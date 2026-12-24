use serde::de::value::{self, StrDeserializer};
use serde::{Deserialize, Serialize};
use std::fmt;
use std::str::FromStr;

/// A pack of gates: a built-in one, or `local` for the repo's own `.gatekeeper/gates/`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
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
    pub fn parse(s: &str) -> Option<PackId> {
        PackId::deserialize(StrDeserializer::<value::Error>::new(s)).ok()
    }
}

impl fmt::Display for PackId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.serialize(f)
    }
}

/// `pack/name`, the name lowercase letters, digits and dashes.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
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

/// A number written in ASCII digits and nothing else: no sign, no space.
#[must_use]
pub fn number<T: FromStr>(s: &str) -> Option<T> {
    let digits = s.bytes().all(|b| b.is_ascii_digit());
    s.parse().ok().filter(|_| digits)
}

/// Whole seconds: a budget.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Secs(pub u32);
