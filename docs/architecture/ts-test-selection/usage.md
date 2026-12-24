# Per-file test selection: how the callers read (#46)

Read this first. These are the call sites once the slices land; `adr.md` says why, `shapes.md` has the types.
Every name here is new. Paths, shas, counts and run numbers are made up.

## A gate asks for it

```toml
# .gatekeeper/gates/unit.toml
about = "unit tests this change can reach"
fix = "fix the failing test the log names"
budget_secs = 300
setup = ["node"]
shards = 4
run = "pnpm vitest run --reporter=default --reporter=json --outputFile={report} {files}"

[select]                              # the table turns per-file selection on for this gate
vitest = "vitest.config.ts"           # the one vitest config this gate's run line uses
always = ["tests/guards/**"]          # repo-wide guards: selected on every run
full = ["pnpm-lock.yaml", "tsconfig.base.json"]   # a change to one of these runs every test
```

- `{files}` is the selected test files of this job's shard. They are passed as arguments, one each, never
  spliced into the line. `{report}` is where the line writes vitest's JSON report; gatekeeper reads each file's
  time from it. A sharded `[select]` gate without `{report}` is refused when the gate file is parsed.
- One gate is one vitest run under one config. A repo with three configs writes three gates; they may share a leg.
- `full` is required, even when empty: the repo says in a reviewed line which files no import graph can follow.
  `.gatekeeper/**` is always in it.
- `[select]` needs `[ts]` (its `install` runs before the selection) and `[scope] graphs` (the projects). It
  replaces `projects` on the gate; `paths` still works and is checked first.

Nothing else is configured. The consumer's workflow file does not change.

## A lane's run

```
$ ./.gatekeeper/run check --gate local/unit
gatekeeper 1.4.0 · legs local · base 3f9c2ab8e1d0 · 3 files changed · host lane · cache reads ["host"] writes ["host"]
ok     local/unit          48.2s /  300s
      selected 37 of 2140 test files in 6.1s: closure 21 · always 9 · readers 5 · widened 2
      list: target/gatekeeper/local-unit.selection.json
1 gates passed · setup 0.2s
```

Other first lines a lane can see:

```
      selected all 2140 test files: `pnpm-lock.yaml` changed (full)
      selected all 2140 test files: no rule selected a test
      selected all 2140 test files: --all or scope full
```

`selection.json` names each selected file and every rule that selected it. It is how a lane answers "why did
this test run" and "why did that one not":

```json
{ "gate": "local/unit", "base": "3f9c2ab8e1d0", "universe": 2140, "digest": "a1b2c3d4…",
  "files": {
    "apps/web/src/price.test.ts": ["closure"],
    "packages/tools/src/config.test.ts": [{ "reads": { "basename": "supabase/config.toml" } }],
    "packages/tools/src/workflows.test.ts": [{ "reads": { "walks": { "dir": ".github/workflows" } } }],
    "packages/ui/src/button.test.ts": [{ "widened": { "former-project": "packages/ui/src/old.ts" } }],
    "tests/guards/licence.test.ts": [{ "always": "path" }] } }
```

A failing test is rerun with the same command: the same tree and base select the same files.

## CI

`gates.yml` gains three steps and no condition; the consumer's `ci.yml` is untouched.

| Job | New step | Decided by |
|---|---|---|
| `plan` | look up the newest timings entry (no download) and hand its exact name to `ci plan` | `ci plan` puts that name in each sharded `[select]` leg's matrix entry |
| each shard | restore the timings entry by that exact name; `check --timings <dir>` | the matrix entry: an empty name means no step |
| `done` | `ci done --timings-out <dir>`, then save the folder | `ci plan` says whether this run writes: only a push to the integration branch |

Each shard works out the same selection from the same commit, base and timings, then runs its own slice:

```
| job      | host          | setup | gate       | took   | budget |    | note                                    |
| unit 1/4 | github-hosted |  41 s | local/unit | 52.0 s |  300 s | ok | 10 of 37 selected (2140) · select 6.0 s |
| unit 2/4 | github-hosted |  39 s | local/unit | 49.5 s |  300 s | ok |  9 of 37 selected (2140) · select 6.2 s |
| unit 3/4 | github-hosted |  40 s | local/unit | 50.1 s |  300 s | ok |  9 of 37 selected (2140) · select 5.9 s |
| unit 4/4 | github-hosted |  44 s | local/unit | 51.3 s |  300 s | ok |  9 of 37 selected (2140) · select 6.1 s |

- selected by local/unit: 37 of 2140 test files: closure 21 · always 9 · readers 5 · widened 2
```

`done` fails the run when the shards of one gate did not work from the same list:

```
FAIL local/unit: its shards selected different lists (1/4 a1b2c3d4, 3/4 9e8f7a6b); rerun all jobs
```

A shard no file fell into prints `skip`, "no selected test file fell in this shard", and passes.
