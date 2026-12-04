# Hotspots, the report of 2026-12-04: the boundaries (#301)

## Who may call whom

Nothing changes: the model uses nothing, the engine uses the model, the cli uses both. No function moves.

| Rule | Kept by |
|---|---|
| The ratchet case's `config.toml` is written by `scripts/gen.sh` only. | `generated` in `arch.toml`: `core/arch` runs the generator and compares |
| Only `cli.rs` reads the process environment. | the `env::var` bans, as before |
| Only `run/cx.rs` writes a `CheckCx` out. | the `CheckCx {` ban, as before |
| In `health/`, only `timed.rs` starts a process. | the `runner::` ban, as before |
| A shared file stays under its limit. | its `[[size]]` table |

This record sets no rule for the engine's `ci.rs`. Today `cmd/ci.rs` is the one caller of its matrix and its
report merger; #305 deletes that caller and what it called.

## Where a shared file splits at its limit

The pull request that would cross a limit makes the split first, in its own commit. Nothing is split now.

| File | What moves out | To | What it must carry |
|---|---|---|---|
| `run/cx.rs` | the four free functions at its end: `platform`, `out_dir`, `default_base`, `pushed_base` | a file beside it in `run/` | `run.rs` re-exports them by name already: that line names the new file |
| `cli.rs` | `Args`, `say`, `usage_error`, `exit`: what is not the environment | `args.rs` beside it | the verbs' imports |
| `health/timed.rs` | the git readers: `package`, `changed`, `soak` | a file beside it in `health/` | that file joins the `runner::` ban's `except` |

## How a listed file is ruled

State matters in one place: what a file on a report becomes.

```
 listed ──▶ judged, in this order
              │
   0  a queued issue deletes it, or the part ─────────▶ nothing; the record names the issue ──▶ waiting
      its pull requests wrote
   1  a tool writes it, or can ───────────────────────▶ generated ────────┐
   2  each PR adds an entry that can be a file ───────▶ a folder, frozen ─┼─▶ decided: never listed again
   3  one owner of what each feature must name, ──────▶ shared, a limit ──┘     │ a shared file reaches its limit
      or a ban names it as the only place                                       ▼
                                                                         split where this record says: decided
   4  something else is written out twice ────────────▶ that is fixed; no mark ─┐
   5  its own feature was built in the window ────────▶ nothing ────────────────┴─▶ waiting

 waiting ──its old PRs pass 14 days──────────────────▶ gone
 waiting ──the named issue deletes it────────────────▶ gone
 waiting ──listed again, no new kind of edit─────────▶ waiting: the same ruling, one line, nothing built
 waiting ──listed again, a new kind of edit──────────▶ listed
```

#174's record gave the order as five steps. Three lines join it:

- Step 0, new: a file that an open, queued issue deletes gets no mark, and neither does a file whose listed pull
  requests all wrote a part such an issue deletes. A mark on it is a line that issue must take out again. The
  record names the issue; what is left of the file is judged when a report lists it again.
- Step 3 also covers a file that a ban in `arch.toml` names as the only place for something. The ban already
  sends every pull request of a kind there; the mark says so, and the limit bounds it.
- Before step 1: if an earlier record ruled on the file and no pull request since has made a new kind of edit,
  the ruling stands.

| State | Files of this report |
|---|---|
| decided: generated | the ratchet case's `config.toml` |
| decided: shared | `run/cx.rs`, `cli.rs`, `health/timed.rs` |
| waiting, on #300 | `ci.yml` |
| waiting, on #300 and #305 | the engine's `ci.rs` |
| waiting | `cmd/check.rs`, the engine's `selftest.rs`, `baseline.rs`, `select/mod.rs`, `tests/selftest.rs`, `tests/perf.rs` |
