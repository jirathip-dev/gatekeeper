# Speed

**Affected projects.** With `[scope]`, a pull request runs a `projects` gate over the projects its change can reach
and every project that needs them. `graphs` names the workspace graphs to read (`cargo`, `pnpm`, `swiftpm`);
`ignore` lists files that widen nothing. A file outside every project, a missing base, `--all` or a `--ci` run
with no `--base` widens the run to everything. When every changed file matches `ignore`, only `core/docs`,
`core/hygiene`, `core/pr-body`, `core/rules` and, if a workflow changed, `core/actionlint` run. Without `[scope]`
a `projects` gate runs once over everything, its `{projects}` empty.

```toml
[scope]
graphs = ["pnpm"]
ignore = ["docs/**", "**/*.md"]
```

**Legs and shards.** A gate runs in its pack's job unless it names a `leg`; `[legs.<name>]` (`platform`, `setup`,
`after`) is an extra job, and `after` waits for one leg and receives its kept files. `shards = 4` splits a gate into
that many jobs (`{shard}` in its `run`), on a lane and in CI alike; `check --shard <i>/<n>` runs one of them.

**Result cache.** `[cache]` turns it on. A gate's key is the sha256 of its input files (those `paths` matches, or
its `projects` and the projects they reach, plus `.gatekeeper/**`; with neither, every tracked file), its toolchain
versions (`setup`, `versions`), its pinned tools, its gate file, the platform and the gatekeeper version. A hit
skips the gate and prints `cached` with the run that proved it. A failure is never remembered. Keys:

- `recheck` (default 10): one hit in that many is rerun; a rerun that fails deletes the record and fails loudly.
  Start at 1 to measure.
- `max_age_days` (default 14): an older record is refused.
- `pull_requests` (default `"own"`): a pull request reads the integration branch's records and its own and writes
  its own; `"read"` writes nothing.

In CI the records live in `check --results <dir>`: `--ci --pr <n>` is a pull request's run, `--ci --push
<integration>` reads nothing and writes the integration records, and any other `--ci` run and `--no-cache` read and
write nothing; `--all` reads nothing. A lane uses a folder on its host.
A `projects` gate run unsharded keeps one record per project, so a change reruns only the projects it reaches; a
sharded job keeps one record for its whole set. Never cached: `cache = false`, a gate that reads the base or the
PR body, keeps files, or has a `run` step with no `setup` or `versions`.

**Budgets.** A gate over its `budget_secs` fails only in a `check --ci` run with a warm cache (`target/` held an
earlier run's output); a cold `--ci` run and a lane mark it `slow` and it passes. An over-budget fail prints the
budget and the `[budgets]` key to raise, never the gate's fix line. A repo may override one in `[budgets]`
(`"rust/clippy" = 240`).

**Three-tier split (PR vs cloud nightly vs release).** Keep `.gatekeeper/gates/` strictly for code verification and separate fast PR feedback from heavy suites:

- **PR gates (`core/pr-speed`).** Every default PR gate must stay within its PR speed budget so PR checks finish in minutes on a single host. Use `[scope]`, `[select]`, and `[cache]` to keep touched-package unit tests fast without dropping PR test coverage.
- **Nightly gates (`when = "nightly"`).** Move full-matrix test runs, coverage (`llvm-cov`), soak/fuzz/sim suites, perf benchmarks, and multi-browser audits to `when = "nightly"` and run them on scheduled cloud CI (`check --ci --nightly`).
- **Release and deploy.** Keep packaging, publishing, promotion, and deploy steps out of `.gatekeeper/gates/`; gate promotions on a green nightly rather than slowing down every PR.
