# Hotspots, week of 2026-11-30: the boundaries (#174)

## Where things go

| Today | After |
|---|---|
| `lib.rs` of the model: ids, the config, the pack tables, the plan's types, 27 lines of exports | `id.rs`, `config.rs`, `packs.rs`, `plan.rs`; `lib.rs` is generated |
| `cli::private_names`, `head`, `head_ref`, `today` | `Facts::read` in the model's `facts.rs`; `cli::facts` passes it the process |
| selftest's `configured` and its four typed `env` lines | `cx.config = …` and one `Facts::read` over the case's `env` |
| `RunCtx` and `CheckCx`: ten fields each for settings and environment values | `config` and `facts` |
| `baseline::with_cx`, a second place that writes `CheckCx` out | deleted: `RunCtx::check` is the one |
| `baseline::write`'s branches for `arch`, `test-health`, `duplication`, `surface` | `baseline` in each of those four check files; `check::baseline` dispatches |
| `baseline::ceilings` | `ratchet/folder.rs` |
| `plan::ci_only`'s list of three capabilities | `Capability::ci_only` in the model's `gate.rs` |
| `config::load` in `check/duplication.rs` and `check/surface.rs` | `cx.config` |
| the cli's `tests/check.rs`: `repo`, `gk`, the gate-file texts | `tests/common/mod.rs` |
| its tests of scope, baselines, kept files, deps, tools, `[off]`, surface | `tests/check_<area>.rs`, one each |
| `README.md` lines 92 to 284 | six pages and five notes under `docs/`; the packs table is deleted |

## Who may call whom

The three layers do not change: the model uses nothing, the engine uses the model, the cli uses both.

| Rule | Kept by |
|---|---|
| Only `cli.rs` reads the process environment. The model and the engine never do; a verb never does. | the `env::var` bans: the one on the engine and the model, and the new one on `cmd/**` |
| `Facts::read` is called by `cli::facts` and by selftest's `case_ctx`, with a lookup each. Nothing else builds a `Facts` from names. | `#[non_exhaustive]`: outside the model it cannot be written out |
| A check reads the config from `cx.config`. Only `core/arch` (its own file) and `core/pin` (which judges the file itself) load one. | the new `config::load` ban on `check/**` |
| `CheckCx` is built by `RunCtx::check` only. `baseline::write` and one gate's run both go through it. | the new `CheckCx {` ban outside `run/cx.rs` |
| `check::<name>::baseline` is called by `check::baseline`, which only `baseline::write` calls. | `check` is `pub(crate)`; the dispatch is generated |
| `plan.rs` does not name a capability. It asks `Capability::ci_only`. | an exhaustive `match` in the model: a new capability does not compile until it answers |
| The model's `lib.rs`, `check/mod.rs`, `cmd/mod.rs`, `Cargo.lock` and the built skill are written by `scripts/gen.sh` only. | `generated` in `arch.toml`: `core/arch` runs the generator and compares |
| `README.md`, the cli's `tests/check.rs` and a merged record take no new line. | `frozen` in `arch.toml` |
| A shared file stays under its limit. | its `[[size]]` table |

## The life of a record

State matters in one place: when a file under `docs/architecture/` may still change.

```
 proposed ──approve──▶ approved ──the pull request merges──▶ frozen ──a later ADR decides otherwise──▶ superseded
   │  ▲
   │  └── revise: the owner's note, the architect rewrites
   └── reject ──▶ reverted
```

| State | Where | What an edit may do |
|---|---|---|
| proposed, approved | the issue's branch: the architect, then the impl lane | anything: the folder is new in the pull request, and a new file is never frozen |
| frozen | the integration branch, from the merge on | reword or remove a line; add a new file to the folder. A hunk that adds a line fails `core/arch` |
| superseded | the same | as frozen. The old text stays; the new ADR says what changed |

`core/arch` reads `frozen` from the base, so the pull request that writes a record is never held by it. Nothing
moves a record back: what a later change removes is said in that change's own ADR.

## How a file gets its mark

The order the 25 were judged in, for the next report:

1. A tool writes it, or can: `generated`.
2. Each pull request adds its own entry, and an entry can be a file: a folder, and the old file `frozen`.
3. Each feature of a kind must name one thing there, and that thing cannot be a file: give the list one owner,
   keep the file small, mark it `shared` with a limit.
4. A pull request edits it only because something else is written out twice: fix that; no mark.
5. Its own feature was built in the window: nothing.
