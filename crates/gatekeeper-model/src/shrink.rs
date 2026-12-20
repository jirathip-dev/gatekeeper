use crate::{Glob, SetName};
use serde::Deserialize;

/// `[shrink]`: shrink-only file lists and optional command-printed counts that only fall, down to zero.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ShrinkConfig {
    pub list: Vec<ShrinkList>,
    pub count: Vec<ShrinkCount>,
}

/// One `[[shrink.list]]`: files matching `globs` (minus `exclude`) must be on `list`, and every listed path must still match.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ShrinkList {
    pub name: SetName,
    pub globs: Vec<Glob>,
    #[serde(default)]
    pub exclude: Vec<Glob>,
    pub list: String,
}

/// One `[[shrink.count]]`: `run` prints a non-negative integer held under `ci/ratchet/shrink-<name>.d`, falling by 1 down to zero.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ShrinkCount {
    pub name: SetName,
    pub run: String,
}
