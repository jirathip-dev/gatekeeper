#[path = "../common/mod.rs"]
mod common;

#[path = "../../../gatekeeper-engine/tests/support/ci.rs"]
mod ci;

#[path = "../../../gatekeeper-engine/tests/support/repo.rs"]
mod memory;

#[path = "../../../gatekeeper-engine/tests/support/shell.rs"]
mod shell;

mod arch_baseline;
mod cache;
mod check;
mod check_baseline;
mod check_budget;
mod check_build_shape;
mod check_ci;
mod check_deps;
mod check_kani;
mod check_kept;
mod check_law;
mod check_legs;
mod check_mutants;
mod check_off;
mod check_pr_speed;
mod check_projects;
mod check_report;
mod check_scope;
mod check_setup;
mod check_shrink_list;
mod check_surface;
mod check_test_runner;
mod check_tools;
mod check_unread;
mod coverage;
mod hygiene;
mod nightly;
mod pin;
mod select;
mod skill;
mod supabase;
mod support;
mod test_health;
mod wrapper;
