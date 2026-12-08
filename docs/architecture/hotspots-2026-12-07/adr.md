# ADR: hotspots, week of 2026-12-07: one test file folded into its folder, one unchanged (#318)

## Summary

Decision: the cli's plan test file moves into the folder of check tests and is deleted. Four of its five pull
requests tested the Actions job matrix that #305 deleted; the rest tests check, with a copy of that folder's
helpers. The engine's selftest test file gets nothing, as ruled twice: untouched since 12-01, it leaves tonight.
Slices: one pull request, one commit: eight tests move unchanged into two files by area, the generator rewrites
the module list, the old file goes.
Open questions: none.

## Status

Proposed 2026-12-08 (architect lane). Nothing is built. Read `usage.md` first.

## Question

The report names two test files, each in 5 of the 45 counted pull requests of the last 14 days. Neither had a
predicted conflict or an update round. The engine's `tests/selftest.rs` was ruled on by #174's record and again by
the record of 2026-12-04. The cli's `tests/plan.rs` is new to a report. Does either still hold something each
pull request must write there?

## What the code says first

The count was reproduced here from `git log` over the 14 days, leaving out the pull requests over 40 files: 5 and
5. Issue numbers are given; the merged pull request is in brackets where it differs.

**The cli's `tests/plan.rs`**, 378 lines, 8 tests

| Pull request | What it wrote there | Today |
|---|---|---|
| #138 (#139), 11-27 | 68 lines: the legs `ci plan --light` drops | deleted by #305 |
| #183 (#184), 12-02 | 104 lines: what `ci plan` and `ci done` do for a body edit | deleted by #305 |
| #189 (#190), 12-03 | 204 lines: the concurrency groups of the Actions workflow | deleted by #305 |
| #300 (#304), 12-04 | 6 lines out: the workflow file that test also read | deleted by #305 |
| #182 (#185), 12-02 | 233 lines: `check` over the crates a change reaches | kept: five tests |
| #305 (#309), 12-05, over 40 files, not counted | 492 lines out: every test of `ci plan` and `ci done` | |

- The file was the home of the `ci` verb's tests. Four of the five pull requests each added a feature of the
  Actions job matrix. #305 deleted the verb, the matrix and those tests.
- What is left: eight tests, every one a run of `check` in a throwaway repo. Two are on legs and shards, six on a
  gate's `projects` and the `[scope]` table.
- Its `CONFIG`, `repo` and `gk` (lines 9 to 43) are byte for byte the three in `tests/check/support.rs` (`diff`
  exit 0).
- `tests/check/` is where #174 put `check`'s tests, one file an area: `main.rs` is generated, the folder is
  collected. `plan.rs` stayed out then because it held another verb's tests.
- Two branches open today edit a file in that folder (#313, #316). Neither touches `plan.rs`.
- drover lists a file only if it is in the integration head's tree (`hotspots.rs`, the `ls-tree` filter). The
  Actions workflow `gates.yml` has 5 counted pull requests today, is marked nowhere, and is not listed.
- By count alone, `plan.rs` falls to 4 on 12-11 at 22:19.

**The engine's `tests/selftest.rs`**, 139 lines, 5 tests

| Pull request | What it wrote there |
|---|---|
| #75 (#93), 11-24 | 6 lines: one more fixture case read in a test of its own subject |
| #104 (#122), #106 (#126), #107 (#130), 11-26 and 11-27 | 1 to 2 lines each: a new gate-file key, written into a gate built field by field |
| #145 (#147), 11-28 | 3 lines: a fixture count |

- All five are older than #174's fix (#178, 12-01, over 40 files, not counted), which builds the gate from a
  gate file's text and counts the fixture folder.
- Nine pull requests have merged since. One changed a gate-file key (#309, `shards`) and four changed the core
  pack's fixture cases (#184, #187, #308, #309). None opened this file. The fix holds.
- By count alone it falls to 4 today, 12-08, at 19:53 (+07:00), when #93 passes out of the 14 days.

## Options

**1. The cli's `tests/plan.rs`**

| Option | Verdict |
|---|---|
| A. Nothing: #305 deleted the cause, and the count falls on 12-11 | No. True of the count, but it leaves `check`'s tests with two homes, one of them named for a verb that is gone and carrying a copy of the other's helpers. The next scope or legs feature appends there again. |
| B. Mark it shared under a limit | No. Nothing must be written there: no rule names it as the only place. |
| C. Keep the two legs tests in it, frozen, and move the rest | No. A frozen file of 60 lines that keeps the three copied helpers alive for two tests. |
| D. Give it a folder of its own, with its own generated list | No. A second folder, list and generator call for what the first already does. |
| E. Move its eight tests into `tests/check/`, two files by area, and delete it | **Yes.** |

**2. The engine's `tests/selftest.rs`**

| Option | Verdict |
|---|---|
| A. Mark it shared so it leaves the report | No, as both earlier records said: nothing in it is shared. |
| B. Split its five tests into a folder | No. They are selftest's own tests, 139 lines, and no pull request has added one since the fix. |
| C. Nothing | **Yes.** |

## Decision

1. **`tests/plan.rs` is deleted.** Its two tests of legs and shards become `tests/check/check_legs.rs`; its six
   tests of a gate's `projects` and the `[scope]` table become `tests/check/check_projects.rs`. Each test, text
   and helper keeps its name and body.
2. **Its `CONFIG`, `repo` and `gk` are not moved.** The new files import the folder's.
3. **`tests/check/main.rs` is regenerated**, never edited: `just gen` adds the two `mod` lines.
4. **Nothing else moves.** The other test files of the cli, the other files of the folder and `support.rs` are
   not edited.
5. **The engine's `tests/selftest.rs` gets no change and no mark.** #174's ruling stands a third time.
6. **One line joins the order of judging** (`boundaries.md`): once the issue that deletes a file's hot part has
   merged, what is left is judged at the next report like any file.

Shapes: `shapes.md`. Boundaries: `boundaries.md`.

## Consequences

- `check`'s tests have one home. A feature on legs, shards, projects or scope opens one area file, or adds one.
- `plan.rs` leaves the report when the pull request merges, because it leaves the tree. `selftest.rs` has left by
  then on the count. While #318 is approved and open, drover counts both as covered and files no new issue.
- The cli has one test binary fewer to link. The tests of it lose about 35 lines and gain none.
- The eight tests change binary, from `plan` to `check`, so their ids change. Nothing in the repo names the old ids.
- On this pull request the test gate sees the eight tests as changed and runs each three times. That is the
  gate's rule for changed tests; each is within the per-test budget today, or every pull request would fail.
- `core/duplication` should count about 35 lines fewer (not measured here: a lane does not run the gate). The
  ceiling is 90 and a step is 10, so the gate will ask for a lower ceiling. The pull request adds that one file.
  A lower ceiling needs no trailer.
- #313 and #316 edit other files of the folder and share nothing with this move. A pull request that adds a file
  there while this one is open shares only `main.rs`: the second to merge runs `just gen` again.
- `git blame` on the moved tests follows the rename for `check_projects.rs` and starts anew for `check_legs.rs`.
- No file under `src/` changes. No behaviour changes. `.drover/arch.toml` does not change.

## How the pull request proves it

```
cargo test -p gatekeeper --test plan -- --list                             # at the base: 8 tests
cargo test -p gatekeeper --test check -- check_legs:: check_projects::     # at the head: 8 passed
cargo test -p gatekeeper --test check -- --list | grep -c ': test'         # at the head: the base's count plus 8
just gen && git diff --exit-code                                           # 0: the list is what the generator writes
test ! -e crates/gatekeeper/tests/plan.rs                                  # 0
git diff <base> --stat -- crates/*/src                                     # empty
```

- The eight names at the head are the eight at the base, each under `check_legs::` or `check_projects::`.
- After the merge, `drover hotspots gatekeeper` lists neither file.

## Slices

One pull request for #318, on this branch, in one commit that leaves the tree green.

| # | Commit | Decisions |
|---|---|---|
| 1 | The eight tests in `check_legs.rs` and `check_projects.rs`, `main.rs` regenerated, `plan.rs` deleted, the lower duplication ceiling if the gate asks | 1 to 4 |

## The `.drover/arch.toml` lines

The pull request adds none. The lines that hold the new layout are in the file since #174, and stay as they are:

```toml
generated = ["crates/gatekeeper/src/cmd/mod.rs", "crates/gatekeeper-engine/src/check/mod.rs", "skill/gatekeeper/**", "Cargo.lock", "crates/gatekeeper-model/src/lib.rs", "crates/gatekeeper/tests/check/main.rs", "packs/core/fixtures/ratchet/list-grew-with-pin-moved/.gatekeeper/config.toml"]
generate = "sh scripts/gen.sh"

[[collect]]
dir = "crates/gatekeeper/tests/check"
glob = "check_*.rs"
```

- The collected folder is `crates/gatekeeper/tests/check`. The old list is `crates/gatekeeper/tests/plan.rs`.
- The old list is not frozen: it is deleted. A `frozen` entry would name a file that is not there, and drover
  already leaves out a file that is not in the tree.
- No line names `crates/gatekeeper-engine/tests/selftest.rs`.
