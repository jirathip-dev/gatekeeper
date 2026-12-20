# Commands

`./.gatekeeper/run <verb>` passes its arguments to the pinned `gatekeeper`.

| Command | What it does |
|---|---|
| `check` | Runs every gate in scope. `--pack <p>`, `--gate <pack/name>`, `--leg <name>`, `--shard <i>/<n>`, `--all` (every project, no cache reads), `--no-cache` (reads and writes nothing), `--base <rev>`, `--pr-body <file>`, `--nightly` (only `when = "nightly"` gates), `--ci` (the CI host kind; with `--pr <n>` or `--push <branch>` for the result cache) |
| `list` | Each gate, its budget and its cache key or why it is not cached. `--pack`, `--gate`, `--json` |
| `pin <version>`, `pin latest` | Checks that release's (or the newest verified release's) signed checksums and rewrites `[pin]`, the `uses:` lines and the wrapper |
| `pin --outdated` | Exits 1 with `pinned <old>, latest <new>` when a newer signed release verifies, 0 when `[pin]` is the latest, 2 when the lookup fails or `[pin]` is the latest that verifies but a newer release is refused (it names each and why) |
| `baseline <pack/name>` | Lists a gate's current findings once; after that it only drops the fixed ones |
| `skill --to <dir>` | Writes the lane skill for the pinned version: each gate's `about`, its fix and how to rerun it |
| `setup --json` | One JSON line per gap the repo or gatekeeper has, read only and offline: see [Setup gaps](#setup-gaps) |
| `selftest` | Every gate of every pack fails each of its fixtures and passes its clean one. `--pack` |
| `supabase status`, `supabase apply --target dev\|prod` | The migration ledger, by the supabase pack's scripts |
| `--version` | The version and the commit it was built from |

Exit 0 when every gate passed, 1 on any `FAIL`, 2 on a usage error.

## Setup gaps

`./.gatekeeper/run setup --json`, run at a repo's root, prints one JSON line per gap and exits 0; a repo with no gaps, or with no `.gatekeeper/config.toml`, prints nothing. drover's gap scan files each line.

```json
{"gap": "rust/mutants", "what": "rust has no mutation testing set up", "fix": "add [rust.mutants] paths = [...] to .gatekeeper/config.toml; ...", "scope": "repo"}
```

- `gap`: a short id, `<language>/<recipe>` or `bench`; a gap keeps its id across runs.
- `what`: one line on what is missing.
- `fix`: what to add or run.
- `scope`: `repo` when the repo can turn it on now (the pack for a language it uses, a recipe's config table or gate file); `tool` when gatekeeper lacks the support (no pack for the language, or no recipe of that kind for it).

A language counts when its root file is there: `Cargo.toml` (rust), `package.json` (ts), `Package.swift` (swift); `go.mod`, `pyproject.toml`, `setup.py`, `requirements.txt`, `Gemfile`, `pom.xml` or `build.gradle` name a language with no pack, one `tool` gap each. For each pack that is on, the recipes are `build-time`, `coverage`, `proptest`, `mutants` and `law`; `bench` (a nightly `needs = ["quiet-host"]` gate) is asked of every repo. A config that does not load exits 2.
