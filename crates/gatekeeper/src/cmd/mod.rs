pub mod baseline;
pub mod check;
pub mod fixture;
pub mod list;
pub mod pin;
pub mod selftest;
pub mod setup;
pub mod skill;
pub mod supabase;

use crate::Caller;
use gatekeeper_engine::Result;

type Verb = fn(&[String], &Caller) -> Result<u8>;

pub(crate) const RUN: &[(&str, Verb)] = &[
    ("baseline", baseline::run),
    ("check", check::run),
    ("fixture", fixture::run),
    ("list", list::run),
    ("pin", pin::run),
    ("selftest", selftest::run),
    ("setup", setup::run),
    ("skill", skill::run),
    ("supabase", supabase::run),
];
