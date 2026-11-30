# Repo-local gates

Each `.gatekeeper/gates/<name>.toml` is gate `local/<name>`, in `check` and in CI from that commit:

```toml
about = "unit tests of the projects this change can reach"
fix = "fix the failing test the log names"
run = "pnpm vitest run --shard={shard} {projects}"
budget_secs = 300
projects = ["apps/*", "packages/*"]    # or paths = ["web/**"]: what it reads
versions = ["node --version"]          # part of the cache key

[[upload]]                             # kept files, pass or fail
name = "coverage"
paths = ["target/coverage/*.json"]
```

Other keys: `[[step]]` instead of `run`, `setup` (`rust`, `node`), `needs` (`containers`, `private-names`),
`platform`, `leg` (whose `[legs.<name>]` may set `after`), `shards` and `cache`. Kept files land in
`target/gatekeeper/files/<name>/` and, in CI, in the job's `gates-<leg>` artifact.
