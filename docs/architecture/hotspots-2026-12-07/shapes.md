# Hotspots, week of 2026-12-07: the shapes (#318)

Nothing in `src/` changes, so there is no type to give. The shapes here are the folder, where each item of the old
file lands, the generated list, the test ids and the ceiling file.

## The folder

```
 crates/gatekeeper/tests/
   common/mod.rs              git                                  unchanged
   plan.rs                    378 lines, 8 tests                   deleted
   check/
     main.rs                  generated: one `mod` line a file     + 2 lines, by `just gen`
     support.rs               CONFIG, repo, gk, the gate texts     unchanged
     check.rs                 the verb's own tests, frozen         unchanged
     check_legs.rs            new: 2 tests, about 60 lines
     check_projects.rs        new: 6 tests, about 285 lines
     check_scope.rs  …        the eleven area files of today       unchanged
```

## Where each item of `tests/plan.rs` lands

| Lines today | Item | Lands in |
|---|---|---|
| 1 to 8 | `mod common` and the imports | gone: each new file imports `crate::common::git` and `crate::support::{CONFIG, gk, repo}` |
| 9 to 43 | `CONFIG`, `repo`, `gk` | gone: byte for byte the three in `support.rs` |
| 45 to 106 | `UNIT`, `workspace`, `a_projects_gate_runs_over_the_affected_projects_and_a_file_outside_them_widens_the_run` | `check_projects.rs` |
| 108 to 162 | `SHARDED`, `DB_LEG`, `SEED_LEG`, `LEGS`, `shards_n_splits_a_gate_on_a_local_run_and_an_after_leg_runs_last`, `a_leg_the_config_does_not_back_is_a_config_error` | `check_legs.rs` |
| 164 to 378 | `CRATES`, `RUST`, `SCOPE`, `NAMES`, `rust_workspace`, `log`, `change`, and the five tests #185 added | `check_projects.rs` |

Every item keeps its name and its body. The nine folder names the tests give `repo` (`affected`, `local-shards`,
`leg-missing`, `legs-chained`, `rust-scoped`, `rust-widened`, `rust-baseline`, `ignore-only`, `unscoped`) are used
by no other test of the crate, so they stay.

## The generated list

`scripts/gen.sh` writes one `mod` line for each file of the folder, sorted. On today's staging, after the move:

```rust
#[path = "../common/mod.rs"]
mod common;

#[path = "../../../gatekeeper-engine/tests/support/ci.rs"]
mod ci;

mod check;
mod check_baseline;
mod check_budget;
mod check_build_shape;
mod check_ci;
mod check_deps;
mod check_kept;
mod check_legs;
mod check_off;
mod check_projects;
mod check_scope;
mod check_surface;
mod check_test_runner;
mod check_tools;
mod support;
```

## The test ids

| | Before | After |
|---|---|---|
| binary | `gatekeeper::plan` | `gatekeeper::check` |
| a test | `shards_n_splits_…` | `check_legs::shards_n_splits_…` |
| run one area | `cargo test -p gatekeeper --test plan` | `cargo test -p gatekeeper --test check check_legs::` |

No file in the repo names a test of the old binary: there is no slow list and no flaky entry for one.

## The ceiling file, if `core/duplication` asks

One new file beside the three in `ci/ratchet/duplication.d`, named by the day and the new ceiling, written by
`baseline core/duplication`. Its one line:

```toml
ceiling = <the count rounded up to a multiple of 10>
```

The three existing ceiling files are not edited.
