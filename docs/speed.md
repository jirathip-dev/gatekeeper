# Speed

**Affected projects.** With `[scope]`, a pull request runs a `projects` gate over the projects its change can reach
and every project that needs them. `graphs` names the workspace graphs to read (`cargo`, `pnpm`, `swiftpm`);
`ignore` lists files that widen nothing. A file outside every project, a missing base, `--all`, a push or a
schedule widens the run to everything. When every changed file matches `ignore`, only `core/docs`,
`core/hygiene`, `core/pr-body`, `core/rules` and, if a workflow changed, `core/actionlint` run. Without `[scope]`
a `projects` gate runs once over everything, its `{projects}` empty.

```toml
[scope]
graphs = ["pnpm"]
ignore = ["docs/**", "**/*.md"]
```

**Legs and shards.** A gate runs in its pack's job unless it names a `leg`; `[legs.<name>]` (`platform`, `setup`,
`after`) is an extra CI job, and `after` waits for one leg and receives its kept files. `shards = { hosted = 4,
self-hosted = 2 }` splits a gate into that many CI jobs (`{shard}` in its `run`); `gates / done` fails when a
planned shard has no report. A lane's host runs it as one shard.

**Result cache.** `[cache]` turns it on. A gate's key is the sha256 of its input files (those `paths` matches, or
its `projects` and the projects they reach, plus `.gatekeeper/**`; with neither, every tracked file), its toolchain
versions (`setup`, `versions`), its pinned tools, its gate file, the platform and the gatekeeper version. A hit
skips the gate and prints `cached` with the run that proved it. A failure is never remembered. Keys:

- `recheck` (default 10): one hit in that many is rerun; a rerun that fails deletes the record and fails loudly.
  Start at 1 to measure.
- `max_age_days` (default 14): an older record is refused.
- `pull_requests` (default `"own"`): a pull request reads the integration branch's records and its own and writes
  its own; `"read"` writes nothing.

A push to the integration branch reads nothing and writes the integration records. A fork's pull request, any other
push, a schedule and `--no-cache` read and write nothing; `--all` reads nothing. A lane uses a folder on its host.
A `projects` gate run unsharded keeps one record per project, so a change reruns only the projects it reaches; a
sharded job keeps one record for its whole set. Never cached: `cache = false`, a gate that reads the base or the
PR body, keeps files, or has a `run` step with no `setup` or `versions`.

**Budgets.** A gate over its `budget_secs` fails only on a pull request's run on a GitHub-hosted runner with a warm
cache; a push or schedule run (its tool caches start cold), a self-hosted runner and a lane's host mark it `slow` and
pass. An over-budget fail prints the budget and the `[budgets]` key to raise, never the gate's fix line. A repo may
override one in `[budgets]` (`"rust/clippy" = 240`).
