# Hotspots, week of 2026-12-07 (#318)

## Summary

Decision: the cli's plan test file moves into the folder of check tests and is deleted. Four of its five pull
requests tested the Actions job matrix that #305 deleted; the rest tests check, with a copy of that folder's
helpers. The engine's selftest test file gets nothing, as ruled twice: untouched since 12-01, it leaves tonight.
Slices: one pull request, one commit: eight tests move unchanged into two files by area, the generator rewrites
the module list, the old file goes.
Open questions: none.

## Read in this order

| File | What |
|---|---|
| `usage.md` | how a feature's test, the moving pull request and the next report read afterwards |
| `adr.md` | the question, what the pull requests did, the options, the decisions, the proof, the `.drover/arch.toml` lines |
| `shapes.md` | the folder, where each item of the old file lands, the generated list, the test ids |
| `boundaries.md` | which test file uses which, which area each file holds, how the two files were ruled |

## The 2 files

| # | File | PRs | Why it is on the report | Ruling |
|---|---|---|---|---|
| 1 | `crates/gatekeeper/tests/plan.rs` | 5 | four pull requests tested the Actions job matrix, which #305 deleted; one built scope's own tests | its eight tests move to `tests/check/`; the file is deleted |
| 2 | `crates/gatekeeper-engine/tests/selftest.rs` | 5 | ruled 12-01 and 12-04: gate fields and fixture counts written out; fixed, and untouched since | nothing; leaves 12-08 at 19:53 |

The first leaves the report when the pull request merges. The second leaves on the count. While #318 is approved
and open, drover counts both as covered.

## On one screen

```
 today                                               after
 ─────                                               ─────
 tests/plan.rs  378 lines, named for `ci plan`       deleted
   CONFIG, repo, gk: a copy of the folder's            (the folder's support.rs has them)
   2 tests of legs and shards                    ──▶ tests/check/check_legs.rs
   6 tests of projects and [scope]               ──▶ tests/check/check_projects.rs

 tests/check/main.rs                                 two more `mod` lines, written by `just gen`

 the engine's tests/selftest.rs                      unchanged, unmarked: third listing, no edit since the fix
```

## What it never does

- Change a test's body or name, a helper, a source file, a verb, a flag or a config key.
- Add a line to `.drover/arch.toml`, a generator, a folder or a dependency.
- Move the cli's other test files (`cache.rs`, `select.rs` and the rest): none is on the report.
- Move a test between the folder's existing files.
- Mark or split the engine's `tests/selftest.rs`.
