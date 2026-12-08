# Hotspots, week of 2026-12-07: how the callers read (#318)

Read this first. These are the edits once the pull request lands; `adr.md` says why. The feature in the examples
(`retries`) is made up.

## A feature changes what `check` does with legs, shards or projects

It opens the area's file in the folder. There is no `tests/plan.rs` to open.

```rust
// crates/gatekeeper/tests/check/check_legs.rs
use crate::support::{CONFIG, gk, repo};
use std::fs;

const SHARDED: &str = "about = \"sharded\"\nfix = \"none\"\nbudget_secs = 5\nshards = 3\nrun = \"echo {shard}\"\n";

#[test]
fn shards_n_splits_a_gate_on_a_local_run_and_an_after_leg_runs_last() {
    let root = repo("local-shards", &format!("{CONFIG}{LEGS}"), &[("unit", SHARDED), ("db", DB_LEG), ("seed", SEED_LEG)]);
    let (code, out) = gk(&root, &["check"], &[]);
    …
}
```

- `repo`, `gk` and `CONFIG` come from the folder's `support.rs`, `git` from `tests/common`. No file writes them
  out again.
- A gate's `projects` and the `[scope]` table are `check_projects.rs`. A gate's `paths` stays `check_scope.rs`.

## A feature tests something of `check` that has no file yet

As before this record, and as #174 decided: one new file in the folder, then the generator.

```
$ $EDITOR crates/gatekeeper/tests/check/check_retries.rs
$ just gen                                  # writes the folder's main.rs: one more `mod` line
$ cargo test -p gatekeeper --test check check_retries::
```

- Two pull requests that each add an area add two files. The one line they share is in `main.rs`, which is
  generated: the second to merge runs `just gen`, never a hand merge.

## The pull request that moves the tests

```
$ git mv crates/gatekeeper/tests/plan.rs crates/gatekeeper/tests/check/check_projects.rs
$ $EDITOR …                                 # the two legs tests and their four texts go to check_legs.rs;
                                            # both files import from support and common; the three copies go
$ just gen
$ cargo test -p gatekeeper --test check -- check_legs:: check_projects::    # 8 passed
$ ./.gatekeeper/run baseline core/duplication                               # only if core/duplication asks
```

- No test body, test name or helper body changes. `shapes.md` lists where each item lands.
- `core/duplication` is expected to ask for a lower ceiling: the copied helpers were about 35 of the lines it
  counts, and a count a whole step under the ceiling is a finding. The answer is one new ceiling file, written by
  the verb the finding names.

## The next report lists the engine's `tests/selftest.rs`

```
| `crates/gatekeeper-engine/tests/selftest.rs` | 5 | 0 | 0 |
```

- It cannot be listed while #318 is approved and open: drover counts both files as covered by it.
- After that, the lane reads the pull requests merged since 2026-12-01 that touched it. None, or only an edit of
  selftest's own tests: the answer is this record's and #174's, in one line, and nothing is built.
- A pull request that adds a line there for its own gate-file key or fixture count is a new kind of edit, and is
  judged afresh.
