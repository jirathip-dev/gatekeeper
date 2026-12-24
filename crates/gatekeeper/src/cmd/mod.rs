pub mod baseline;
pub mod check;
pub mod fixture;
pub mod list;
pub mod pin;
pub mod replay;
pub mod selftest;
pub mod setup;
pub mod skill;
pub mod supabase;

use gatekeeper_engine::Result;
use std::process::ExitCode;

type Verb = fn(&[String]) -> Result<ExitCode>;

pub(crate) const RUN: &[(&str, Verb)] = &[
    ("baseline", baseline::run),
    ("check", check::run),
    ("fixture", fixture::run),
    ("list", list::run),
    ("pin", pin::run),
    ("replay", replay::run),
    ("selftest", selftest::run),
    ("setup", setup::run),
    ("skill", skill::run),
    ("supabase", supabase::run),
];
