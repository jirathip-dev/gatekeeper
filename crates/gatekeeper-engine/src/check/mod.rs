pub mod anti_slop;
pub mod arch;
pub mod banned_apis;
pub mod build_shape;
pub mod clippy_complexity;
pub mod deny_floor;
pub mod deps;
pub mod docs;
pub mod duplication;
pub mod fuzz;
pub mod hygiene;
pub mod knip;
pub mod lint_floor;
pub mod machete;
pub mod mutants;
pub mod oxlint;
pub mod oxlint_complexity;
pub mod pin;
pub mod pr_body;
pub mod pr_speed;
pub mod ratchet;
pub mod rules;
pub mod shrink_list;
pub mod surface;
pub mod swift_tokens;
pub mod swift_warnings;
pub mod test_health;
pub mod test_runner;
pub mod test_sleeps;
pub mod tsc;
pub mod unused_pub;

use crate::baseline::Written;
use crate::run::CheckCx;
use crate::{Error, Result};

pub const NAMES: &[&str] = &[
    "anti-slop",
    "arch",
    "banned-apis",
    "build-shape",
    "clippy-complexity",
    "deny-floor",
    "deps",
    "docs",
    "duplication",
    "fuzz",
    "hygiene",
    "knip",
    "lint-floor",
    "machete",
    "mutants",
    "oxlint",
    "oxlint-complexity",
    "pin",
    "pr-body",
    "pr-speed",
    "ratchet",
    "rules",
    "shrink-list",
    "surface",
    "swift-tokens",
    "swift-warnings",
    "test-health",
    "test-runner",
    "test-sleeps",
    "tsc",
    "unused-pub",
];

pub fn run(name: &str, cx: &CheckCx) -> Result<Vec<String>> {
    match name {
        "anti-slop" => anti_slop::run(cx),
        "arch" => arch::run(cx),
        "banned-apis" => banned_apis::run(cx),
        "build-shape" => build_shape::run(cx),
        "clippy-complexity" => clippy_complexity::run(cx),
        "deny-floor" => deny_floor::run(cx),
        "deps" => deps::run(cx),
        "docs" => docs::run(cx),
        "duplication" => duplication::run(cx),
        "fuzz" => fuzz::run(cx),
        "hygiene" => hygiene::run(cx),
        "knip" => knip::run(cx),
        "lint-floor" => lint_floor::run(cx),
        "machete" => machete::run(cx),
        "mutants" => mutants::run(cx),
        "oxlint" => oxlint::run(cx),
        "oxlint-complexity" => oxlint_complexity::run(cx),
        "pin" => pin::run(cx),
        "pr-body" => pr_body::run(cx),
        "pr-speed" => pr_speed::run(cx),
        "ratchet" => ratchet::run(cx),
        "rules" => rules::run(cx),
        "shrink-list" => shrink_list::run(cx),
        "surface" => surface::run(cx),
        "swift-tokens" => swift_tokens::run(cx),
        "swift-warnings" => swift_warnings::run(cx),
        "test-health" => test_health::run(cx),
        "test-runner" => test_runner::run(cx),
        "test-sleeps" => test_sleeps::run(cx),
        "tsc" => tsc::run(cx),
        "unused-pub" => unused_pub::run(cx),
        _ => Err(Error(format!("no built-in check `{name}`"))),
    }
}

pub fn baseline(name: &str, cx: &CheckCx) -> Option<Result<Written>> {
    match name {
        "arch" => Some(arch::baseline(cx)),
        "build-shape" => Some(build_shape::baseline(cx)),
        "duplication" => Some(duplication::baseline(cx)),
        "mutants" => Some(mutants::baseline(cx)),
        "shrink-list" => Some(shrink_list::baseline(cx)),
        "surface" => Some(surface::baseline(cx)),
        "test-health" => Some(test_health::baseline(cx)),
        _ => None,
    }
}
