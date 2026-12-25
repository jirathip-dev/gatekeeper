use serde::de::value::{self, StrDeserializer};
use serde::{Deserialize, Serialize};
use std::fmt;
use std::str::FromStr;
use std::time::Duration;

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

impl Secs {
    /// When a gate over this budget is killed: at five times it, and never under 5 s.
    #[must_use]
    pub fn limit(self) -> Duration {
        Duration::from_secs(u64::from(self.0).max(1) * 5)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_pack_reads_back_from_its_name() {
        let names = ["core", "rust", "swift", "ts", "supabase", "local"];
        let packs = names.map(|n| PackId::parse(n).expect(n));
        assert_eq!(packs.map(|p| p.to_string()), names);
        assert_eq!(packs[..5], PackId::BUILT_IN);
        assert_eq!(PackId::parse("go"), None);
    }

    #[test]
    fn a_gate_is_killed_at_five_times_its_budget() {
        let limits = [0, 1, 7].map(|n| Secs(n).limit().as_secs());
        assert_eq!(limits, [5, 5, 35]);
    }

    #[test]
    fn a_gate_id_is_a_pack_and_a_plain_name() {
        let id = GateId::try_from("rust/pr-2".to_owned()).expect("id");
        assert_eq!((id.pack, id.name()), (PackId::Rust, "pr-2"));
        assert_eq!(id.file_stem(), "rust-pr-2");
        assert_eq!(format!("[{id:11}]"), "[rust/pr-2  ]");
        assert_eq!(String::from(id), "rust/pr-2");
        for bad in ["rust", "rust/", "rust/A", "rust/a_b", "go/a", "rust/a/b"] {
            let err = GateId::try_from(bad.to_owned()).expect_err(bad);
            assert_eq!(err, format!("`{bad}` is not a gate id (pack/name)"));
        }
    }
}
