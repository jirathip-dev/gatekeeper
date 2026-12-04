# ADR: hotspots, the report of 2026-12-04: one generated file, three shared, eight unmarked (#301)

## Summary

Decision: of the 12 files, one is edited by hand at every release and becomes generated. Three are the one place
a rule lets something be written, and are marked shared under a size limit. Eight get no mark: the record of
2026-12-01 fixed six, and #300 and #305 delete the other two's cause (the Actions workflow and the code feeding it).
Slices: one pull request in two commits: the generated fixture, then the shared marks. No source file changes.
Open questions: one. The report counts pull requests merged before a file was ruled on, so eight of these twelve
came back after four days. File a drover issue so it counts from the ruling?

## Status

Proposed 2026-12-04 (architect lane). Revised the same day on the owner's note (q5146): `ci.yml` and the engine's
`ci.rs` are no longer marked, and `cmd/ci.rs` is not named. Nothing is built. Read `usage.md` first.

## Question

The report names 12 files, each in 5 to 9 of the 71 counted pull requests of the last 14 days. None had a predicted
conflict or an update round. The repo is 14 days old, so the window is its whole history. Eight of the 12 were
ruled on by #174's record (`hotspots-2026-11-30`), merged on 2026-12-01; four are new to a report. Which of the 12
hold something each pull request must write there, which does the window only remember, and which are about to
be deleted?

## What the code says first

The count was reproduced here from `git log` since 2026-11-20, leaving out the 22 pull requests over 40 files: 71
pull requests and the report's number for every file. Four merged after #174's: #184, #185, #187 and #190.

| Files | What their pull requests did |
|---|---|
| the ratchet case's `config.toml` | All 6 changed one line: the `[pin]` version, at releases 1.5.1 to 1.10.1 (a seventh, 1.8.0, was inside a sweep). `config::load` refuses a `[pin]` that names another version than the binary's, and the case needs a release pin because its base says `pin = "checkout"`. |
| `ci.yml` | Three are from day one. The three since changed only the header: the schedule trigger (#140), `permissions` and `concurrency` (#184), the concurrency group (#190). #300 deletes the file with `gates.yml` and the other four workflows. |
| `ci.rs` | Five features, one each: cache records, shard timings, `[off]`, coverage, body edits. Each added a key to the job matrix `ci plan` prints or a line to what `ci done` reads back. `gates.yml` was the only reader of that matrix. |
| `run/cx.rs` | Since #174: #185 gave a check the projects its run covers, 9 lines here and three call sites. It is neither a setting nor an environment value, so it could go nowhere else. |
| `cli.rs` | Since #174: #184 added one reader, 10 lines, for a body edit. The same kind of change took #170 13 lines in 5 files. |
| `health/timed.rs` | Three are test health's own slices (#122, #123, #130), one is its own fix (#181), one a rename across every caller (#135). The slices landed here because each needed git or a rerun. |
| `baseline.rs` | Since #174: #185 changed its own rule (a stale entry of a project that did not run) and the two call sites. |
| `cmd/check.rs`, `selftest.rs`, both tests, `select/mod.rs` | Nothing since #174. |

- #174's fix held. A value from the environment (#184) and a new input of a check (#185) each opened one of the
  five spine files, not five.
- Three of the 12 are named by a ban in `.drover/arch.toml` as the only place for something: `env::var` outside
  `cli.rs`, `CheckCx {` outside `run/cx.rs`, `runner::` in `health/` outside `timed.rs`. A ban of that shape sends
  every pull request of a kind to one file. That is what "shared" means.
- Nothing reads the job matrix once #300 lands. Read on its branch (`issue-300`, in a fix round): every file
  under `.github/workflows` is gone, and no pipeline, script or wrapper calls `ci plan` or `ci done`. The fleet's
  check is one `check` process, and `run.rs` runs every leg, shard and after-leg of the plan inside it.
- What is left of `ci.rs` after #305, by today's callers: `secs` and `cache_line`, the two formatters `check`
  prints with (`cmd/check.rs`, `select/mod.rs`). Every other function has one caller, `cmd/ci.rs`, which #305
  deletes. Shards and after-legs are planned in `plan.rs` and run in `run.rs`, both shared already; none of that
  is in `ci.rs`.
- Rehearsed on this branch: writing the case's config from the workspace version gives today's bytes (`cmp`
  exit 0). The built skill quotes the file, and `just gen` already rewrites the skill.
- By count alone, with no new pull request: `ci.yml` leaves today, `ci.rs` on 12-05, four files on 12-06,
  `baseline.rs` and `cli.rs` on 12-07, `tests/selftest.rs` on 12-08, `timed.rs` on 12-10, `cx.rs` on 12-11. The
  fixture never leaves: seven releases in six days.

## Options

**1. The ratchet case's version line**

| Option | Verdict |
|---|---|
| A. Leave it | No. It is the one hand edit a release still has beside the version itself, and the report's only file that gets hotter. |
| B. Selftest fills a `{version}` placeholder when it lays a case | No. Engine code for one case; the `fixture` verb and the skill's example would show a config that does not load. |
| C. The case drops the `pin` key instead of naming a release | No. It passes only because the check compares the raw key; it is not what a release does. |
| D. `scripts/gen.sh` writes the file from the workspace version | **Yes.** |

**2. `ci.yml`**

| Option | Verdict |
|---|---|
| A. Shared, under a limit (this record's first draft) | No. #300 deletes the file; the mark and its `[[size]]` table would be two lines #300 must take out again. |
| B. Split it per area | No. The same, with more to delete. |
| C. Nothing; the record names #300 | **Yes.** It leaves the report today by count, and for good when #300 merges. |

**3. The engine's `ci.rs`**

| Option | Verdict |
|---|---|
| A. Shared, under a limit (the first draft) | No. What made it a meeting point was the matrix, and its reader is deleted by #300, its writer by #305. #305 would have to remove the mark. |
| B. Rule it on what survives #305 | No mark comes of it: two formatters of `check`'s own output, about 20 lines, that no feature writes into. Shards and after-legs survive in files that are shared already. |
| C. Nothing; the record names #300 and #305 | **Yes.** Where the two formatters live afterwards is #305's to decide; no line of this record is in its way. |

**4. The three files a ban names as the only place**

| Option | Verdict |
|---|---|
| A. Leave `cx.rs` and `cli.rs` unmarked, as #174 did | No. #174 expected them to go quiet. Each took an edit within two days, and rightly: the ban sends it there. |
| B. Move the readers on (the event's readers to the model, as `Facts` was) | No. That moves the meeting point to another file; it does not remove it. |
| C. Shared, under a limit | **Yes.** |

**5. The six with nothing new**

| Option | Verdict |
|---|---|
| A. Mark them shared so they leave the report now | No, as #174 said: nothing in them is shared, and a mark that means nothing hides one that does. |
| B. Nothing | **Yes.** |

## Decision

1. **The ratchet case's config is generated.** `scripts/gen.sh` writes all seven lines of
   `packs/core/fixtures/ratchet/list-grew-with-pin-moved/.gatekeeper/config.toml`, with the version read from
   `[workspace.package]`, before it builds the skill. Nobody edits the file.
2. **Three files are shared, each under a size limit**: `run/cx.rs` 200 lines, and `cli.rs` and
   `health/timed.rs` 300.
3. **Each shared file's split is named now**, in `boundaries.md`. The pull request that reaches the limit makes
   that split first.
4. **Two files get no mark because their cause is being deleted**: `ci.yml` by #300, the engine's `ci.rs` by #300
   and #305. `cmd/ci.rs`, which #305 deletes, is not on the report and is not named in `arch.toml`.
5. **Six files get no change and no mark**: `cmd/check.rs`, the engine's `selftest.rs`, `baseline.rs`,
   `select/mod.rs` and the two test files.
6. **Three lines join #174's order of judging** (`boundaries.md`): a file a queued issue deletes is not marked; a
   file a ban names as the only place is shared; a file an earlier record ruled on, with no new kind of edit
   since, keeps its ruling.

This changes #174's ruling for `cx.rs` and `cli.rs` from "cause removed, no mark" to "shared". That record is
frozen and stays as written.

Shapes: `shapes.md`. Boundaries and the order of judging: `boundaries.md`.

## Consequences

- A release is one hand-edited line and `just gen`, which now writes the lockfile, the case's config and the skill.
- A hand edit of the case's config fails `core/arch` until `just gen` is run.
- Four files leave the report when the pull request merges. The other eight leave by the dates above. A report
  that runs after the merge and before 12-08 can still list `baseline.rs` or `tests/selftest.rs`; `usage.md` says
  what that lane does, which is nothing.
- #300 and #305 find no line of this record to undo: neither a file they delete nor a part they remove is named
  in `arch.toml`. #305's note on that falls away.
- `cli.rs` stays shared through #305. That issue takes the `GITHUB_*` readers out of it, so it shrinks; the ban
  that makes it the only place for an environment read stays, and so does the mark.
- `cx.rs`, `cli.rs` and `timed.rs` keep taking edits, as designed. What bounds them is the limit, not the report.
- `cx.rs` has 34 lines of room, `cli.rs` 43, `timed.rs` 65.
- `.drover/arch.toml` grows by 4 lines: to 235 of its 300 on today's staging, to 216 once #300 has merged.
- This pull request and #300 both edit the `shared` line of `arch.toml`. Whichever merges second takes an update
  round on that one line; the lines for both bases are below.
- No file under `src/` or `tests/` changes. No behaviour changes.

## How the pull request proves it

```
just gen && git diff --exit-code                         # 0: the generator writes what is committed
git diff --exit-code <base> -- packs/ skill/             # 0: the fixture and the built skill are the same bytes
./.gatekeeper/run check --gate core/arch                 # 0: the marks load, every shared file is under its limit
```

- A release, rehearsed and not committed: change the version line, run `just gen`, and `git diff --stat` names
  `Cargo.toml` (1 line), `Cargo.lock` (3), the case's config (1) and two files of the skill.
- A hand edit, rehearsed and not committed: change the case's version, and `check --gate core/arch` exits 1 naming
  the file.
- The fleet's check runs selftest, and with it the case, against the generated file.

## Slices

One pull request for #301, on this branch. Each commit leaves the tree green and carries its own `arch.toml` lines.

| # | Commit | Decisions |
|---|---|---|
| 1 | The ratchet case's config, written by `scripts/gen.sh` | 1 |
| 2 | The shared marks and their limits | 2 |

## The `.drover/arch.toml` lines

Commit 1: the `generated` key gains one entry. `generate` does not change.

```toml
generated = ["crates/gatekeeper/src/cmd/mod.rs", "crates/gatekeeper-engine/src/check/mod.rs", "skill/gatekeeper/**", "Cargo.lock", "crates/gatekeeper-model/src/lib.rs", "crates/gatekeeper/tests/check/main.rs", "packs/core/fixtures/ratchet/list-grew-with-pin-moved/.gatekeeper/config.toml"]
generate = "sh scripts/gen.sh"
```

Commit 2: the `shared` key gains three entries, at its end. On today's staging:

```toml
shared = ["crates/gatekeeper-engine/src/run.rs", "Cargo.toml", ".drover/arch.toml", ".gatekeeper/config.toml", ".github/workflows/gates.yml", "crates/gatekeeper-engine/src/plan.rs", "crates/gatekeeper-engine/src/run/gate.rs", "crates/gatekeeper-model/src/config.rs", "crates/gatekeeper-model/src/gate.rs", "crates/gatekeeper-model/src/report.rs", "crates/gatekeeper-engine/src/health/timed.rs", "crates/gatekeeper-engine/src/run/cx.rs", "crates/gatekeeper/src/cli.rs"]
```

On a base that has #300, which took `gates.yml` out:

```toml
shared = ["crates/gatekeeper-engine/src/run.rs", "Cargo.toml", ".drover/arch.toml", ".gatekeeper/config.toml", "crates/gatekeeper-engine/src/plan.rs", "crates/gatekeeper-engine/src/run/gate.rs", "crates/gatekeeper-model/src/config.rs", "crates/gatekeeper-model/src/gate.rs", "crates/gatekeeper-model/src/report.rs", "crates/gatekeeper-engine/src/health/timed.rs", "crates/gatekeeper-engine/src/run/cx.rs", "crates/gatekeeper/src/cli.rs"]
```

The existing 300-line `[[size]]` table gains two paths:

```toml
[[size]]
paths = [".drover/arch.toml", "crates/gatekeeper-engine/src/plan.rs", "crates/gatekeeper-model/src/report.rs", "crates/gatekeeper-engine/src/health/timed.rs", "crates/gatekeeper/src/cli.rs"]
max_file_lines = 300
```

One table after the last `[[size]]` table:

```toml
[[size]]
paths = ["crates/gatekeeper-engine/src/run/cx.rs"]
max_file_lines = 200
```

No line names `.github/workflows/ci.yml`, `crates/gatekeeper-engine/src/ci.rs` or `crates/gatekeeper/src/cmd/ci.rs`.
