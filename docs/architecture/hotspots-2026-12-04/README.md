# Hotspots, the report of 2026-12-04 (#301)

## Summary

Decision: of the 12 files, one is edited by hand at every release and becomes generated. Three are the one place
a rule lets something be written, and are marked shared under a size limit. Eight get no mark: the record of
2026-12-01 fixed six, and #300 and #305 delete the other two's cause (the Actions workflow and the code feeding it).
Slices: one pull request in two commits: the generated fixture, then the shared marks. No source file changes.
Open questions: one. The report counts pull requests merged before a file was ruled on, so eight of these twelve
came back after four days. File a drover issue so it counts from the ruling?

## Read in this order

| File | What |
|---|---|
| `usage.md` | how a release, a new run input and the next report read afterwards, and what #300 and #305 find |
| `adr.md` | the question, what the pull requests did, the options, the decisions, the proof, the `.drover/arch.toml` lines |
| `shapes.md` | the generated fixture, what `scripts/gen.sh` writes, each shared file's limit |
| `boundaries.md` | which file is the only place for what, where each splits at its limit, how a listed file is ruled |

The report is the second one titled "week of 2026-11-30". The first is #174's record, `hotspots-2026-11-30`, which is
frozen; this folder is named for the day the report ran.

Revised on 2026-12-04, on the owner's note: `ci.yml` and the engine's `ci.rs` were marked shared in the first
draft and are not marked now.

## The 12 files

"Since" counts the four pull requests merged after #174's (#184, #185, #187, #190).

| # | File | PRs | Since | Why it is on the report | Ruling |
|---|---|---|---|---|---|
| 1 | `crates/gatekeeper/src/cmd/check.rs` | 9 | 0 | ruled 12-01: a setting crossed it; fixed | nothing; leaves 12-06 |
| 2 | `crates/gatekeeper-engine/src/selftest.rs` | 8 | 0 | ruled 12-01: the same | nothing; leaves 12-06 |
| 3 | `crates/gatekeeper-engine/src/run/cx.rs` | 7 | 1 | the two run contexts: a ban makes it the only place | shared, 200 lines |
| 4 | `crates/gatekeeper-engine/tests/selftest.rs` | 7 | 0 | ruled 12-01: counts and a gate written out; fixed | nothing; leaves 12-08 |
| 5 | `.github/workflows/ci.yml` | 6 | 2 | the caller's header: triggers, permissions, concurrency | nothing: #300 deletes it; leaves today |
| 6 | `crates/gatekeeper-engine/src/baseline.rs` | 6 | 1 | ruled 12-01: named each baseline writer; fixed | nothing; leaves 12-07 |
| 7 | `crates/gatekeeper-engine/tests/perf.rs` | 6 | 0 | ruled 12-01: the gate count as a literal; fixed | nothing; leaves 12-06 |
| 8 | `crates/gatekeeper/src/cli.rs` | 6 | 1 | the environment's readers: a ban makes it the only place | shared, 300 lines |
| 9 | `packs/core/fixtures/ratchet/list-grew-with-pin-moved/.gatekeeper/config.toml` | 6 | 2 | every release rewrites its version line by hand | generated |
| 10 | `crates/gatekeeper-engine/src/ci.rs` | 5 | 1 | the job matrix for `gates.yml`, and what it read back | nothing: #300 deletes the reader, #305 the matrix; leaves 12-05 |
| 11 | `crates/gatekeeper-engine/src/health/timed.rs` | 5 | 0 | test health's one module that starts a process, by a ban | shared, 300 lines |
| 12 | `crates/gatekeeper-engine/src/select/mod.rs` | 5 | 0 | ruled 12-01: its own feature's slices | nothing; leaves 12-06 |

Generated and shared files leave the report when the pull request merges. The eight marked "nothing" leave on the
day shown, when their old pull requests pass out of the 14 days, unless a new one touches them.

## On one screen

```
 today                                              after
 ─────                                              ─────
 a release: Cargo.toml, one line                    Cargo.toml, one line
   + the ratchet case's [pin] version, by hand      `just gen` writes Cargo.lock, the case's config, the skill

 cx.rs, cli.rs, timed.rs: unmarked, though          shared: a ban already makes each the only place;
   a ban sends every edit of a kind there             a limit says when it splits, and where

 ci.yml, ci.rs: the Actions caller and the          no mark: #300 deletes the workflows, #305 the matrix;
   job matrix the engine prints for it                neither finds a line of this record to undo

 six files ruled on 12-01, listed again             no mark, no change: gone from the report by 12-08
```

## What it never does

- Change a source file, a test, a verb, a flag, a config key, a workflow or a check's name.
- Change a byte of the fixture: the generator writes today's seven lines.
- Add a dependency or a generator: one more file is written by the script the repo already has.
- Name in `arch.toml` a file that #300 or #305 deletes.
- Edit #174's record.
