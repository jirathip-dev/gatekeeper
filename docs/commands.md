# Commands

`./.gatekeeper/run <verb>` passes its arguments to the pinned `gatekeeper`.

| Command | What it does |
|---|---|
| `check` | Runs every gate in scope. `--pack <p>`, `--gate <pack/name>`, `--leg <name>`, `--shard <i>/<n>`, `--all` (every project, no cache reads), `--no-cache` (reads and writes nothing), `--base <rev>`, `--pr-body <file>` |
| `list` | Each gate, its budget and its cache key or why it is not cached. `--pack`, `--gate`, `--json` |
| `pin <version>`, `pin latest` | Checks that release's (or the newest verified release's) signed checksums and rewrites `[pin]`, the `uses:` lines and the wrapper |
| `pin --outdated` | Exits 1 with `pinned <old>, latest <new>` when a newer signed release verifies, 0 when `[pin]` is the latest, 2 when the lookup fails |
| `baseline <pack/name>` | Lists a gate's current findings once; after that it only drops the fixed ones |
| `skill --to <dir>` | Writes the lane skill for the pinned version: each gate's `about`, its fix and how to rerun it |
| `selftest` | Every gate of every pack fails each of its fixtures and passes its clean one. `--pack` |
| `ci plan`, `ci done` | Used by `gates.yml`: the job matrix (`--pack`, `--runners`, `--all`, `--light`: no `[legs.*]` job on a pull request) and the final verdict over the jobs' reports (`--reports`, `--light`, `--verdict`: a full run writes its problems there, a body edit keeps the lines of the gates it did not run again) |
| `supabase status`, `supabase apply --target dev\|prod` | The migration ledger, by the supabase pack's scripts |
| `--version` | The version and the commit it was built from |

Exit 0 when every gate passed, 1 on any `FAIL`, 2 on a usage error.
