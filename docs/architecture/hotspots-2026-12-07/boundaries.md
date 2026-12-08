# Hotspots, week of 2026-12-07: the boundaries (#318)

## Who may use whom

Nothing in `src/` moves: the model uses nothing, the engine uses the model, the cli uses both. In the cli's tests:

```
 tests/check/check_<area>.rs ──▶ tests/check/support.rs ──▶ (std only)
              │
              └────────────────▶ tests/common/mod.rs ◀── the test files beside the folder
```

- An area file uses `support` and `common`. It uses no other area file: what two areas need goes to `support.rs`.
  This move needs nothing added there.
- `check_legs.rs` and `check_projects.rs` start a process the way every file of the folder does: through `gk`
  and `git`. Only `check_projects.rs` also calls `cargo generate-lockfile`, as the old file did.

| Rule | Kept by |
|---|---|
| The folder's `main.rs` is written by `scripts/gen.sh` only. | `generated` in `arch.toml`, since #174 |
| A new area of `check`'s tests is a new `check_<area>.rs`. | the `[[collect]]` table for the folder, since #174 |
| `check.rs`, the verb's own tests, takes no new line. | `frozen` in `arch.toml`, since #174 |
| `tests/plan.rs` is not listed again. | it is not in the tree: drover lists only files of the integration head |

This record adds no rule. The other test files beside the folder (`cache.rs`, `coverage.rs`, `select.rs` and the
rest) are on no report and are not touched.

## Which file holds which area

| File | Area |
|---|---|
| `check_legs.rs` | legs, `after` legs and `shards` on a run of `check`; a leg the config does not back |
| `check_projects.rs` | a gate's `projects`: the affected projects, the `[scope]` table, when a run widens to every project |
| `check_scope.rs` (unchanged) | a gate's `paths`: skipped when no changed file matches |
| `check_ci.rs` (unchanged) | `--ci`, `--pr`, `--push`; its one test of the `shards` key's shape stays where #305 put it |

## How a listed file is ruled

State matters in one place: what a file on a report becomes. The chart and the order of judging are in the record
of 2026-12-04 (`hotspots-2026-12-04/boundaries.md`). The two files of this report take these paths through it:

```
 tests/plan.rs
   listed ──▶ step 0: an issue deleted the part its pull requests wrote; #305 has merged,
              so what is left is judged now
          ──▶ step 2: its tests can each be a file of a collected folder ──▶ moved, the old file deleted
          ──▶ decided: gone from the tree when the pull request merges

 tests/selftest.rs (the engine's)
   waiting since 2026-12-01 ──▶ listed again, no new kind of edit ──▶ waiting: the same ruling
          ──▶ gone: 4 pull requests in the window from 2026-12-08 19:53 (+07:00)
```

One line joins the order, at step 0: once the deleting issue has merged, what is left of the file is judged at
the next report by steps 1 to 5, as any file is. The record of 2026-12-04 said so for the engine's `ci.rs`; this is
the first file it happens to.

| State | Files of this report |
|---|---|
| decided: moved into a collected folder, deleted | the cli's `tests/plan.rs` |
| waiting | the engine's `tests/selftest.rs` |
