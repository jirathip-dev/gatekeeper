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

use crate::Result;
use crate::baseline::Written;
use crate::run::CheckCx;

type Table<T> = &'static [(&'static str, fn(&CheckCx) -> Result<T>)];

pub(crate) const RUN: Table<Vec<String>> = &[
    ("anti-slop", anti_slop::run),
    ("arch", arch::run),
    ("banned-apis", banned_apis::run),
    ("build-shape", build_shape::run),
    ("clippy-complexity", clippy_complexity::run),
    ("deny-floor", deny_floor::run),
    ("deps", deps::run),
    ("docs", docs::run),
    ("duplication", duplication::run),
    ("fuzz", fuzz::run),
    ("hygiene", hygiene::run),
    ("knip", knip::run),
    ("lint-floor", lint_floor::run),
    ("machete", machete::run),
    ("mutants", mutants::run),
    ("oxlint", oxlint::run),
    ("oxlint-complexity", oxlint_complexity::run),
    ("pin", pin::run),
    ("pr-body", pr_body::run),
    ("pr-speed", pr_speed::run),
    ("ratchet", ratchet::run),
    ("rules", rules::run),
    ("shrink-list", shrink_list::run),
    ("surface", surface::run),
    ("swift-tokens", swift_tokens::run),
    ("swift-warnings", swift_warnings::run),
    ("test-health", test_health::run),
    ("test-runner", test_runner::run),
    ("test-sleeps", test_sleeps::run),
    ("tsc", tsc::run),
    ("unused-pub", unused_pub::run),
];

pub(crate) const BASELINE: Table<Written> = &[
    ("arch", arch::baseline),
    ("build-shape", build_shape::baseline),
    ("duplication", duplication::baseline),
    ("mutants", mutants::baseline),
    ("shrink-list", shrink_list::baseline),
    ("surface", surface::baseline),
    ("test-health", test_health::baseline),
];
