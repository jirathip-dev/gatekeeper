pub(crate) mod arch;
pub mod baseline;
pub mod cache;
pub(crate) mod check;
pub mod ci;
pub mod config;
pub(crate) mod docs;
pub mod fetch;
pub mod fs;
pub mod graph;
pub mod health;
pub(crate) mod kept;
pub mod packs;
pub mod pin;
pub mod plan;
pub mod programs;
pub mod ratchet;
pub mod repo;
pub mod run;
pub(crate) mod runner;
pub mod scope;
pub mod select;
pub mod selftest;
pub mod setup;
pub mod skill;
pub(crate) mod text;

use std::fmt;
use std::path::Path;

/// A config, pack, tool or process error, with what it concerns.
#[derive(Debug)]
pub struct Error(pub String);

impl Error {
    pub fn at(path: &Path, e: impl fmt::Display) -> Error {
        Error(format!("{}: {e}", path.display()))
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl From<String> for Error {
    fn from(e: String) -> Error {
        Error(e)
    }
}

impl From<serde_json::Error> for Error {
    fn from(e: serde_json::Error) -> Error {
        Error(e.to_string())
    }
}

impl From<toml::ser::Error> for Error {
    fn from(e: toml::ser::Error) -> Error {
        Error(e.to_string())
    }
}

pub type Result<T> = std::result::Result<T, Error>;

pub(crate) fn refuse<T>(bad: Option<T>, why: impl FnOnce(T) -> String) -> Result<()> {
    bad.map_or(Ok(()), |bad| Err(Error(why(bad))))
}

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// The commit this binary was built from, stamped by the release build as `GATEKEEPER_BUILD`.
pub const BUILD: Option<&str> = option_env!("GATEKEEPER_BUILD");

/// A hash of the sources and packs this binary was built from: a checkout's identity in a result's key.
pub const SOURCE: &str = env!("GATEKEEPER_SOURCE");

#[cfg(test)]
extern crate self as gatekeeper_engine;

#[cfg(test)]
#[path = "testing/tests.rs"]
mod testing;
