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

A `projects` gate gets the affected project roots in `{projects}` and, for a Cargo workspace, the matching
`cargo` arguments in `{cargo-packages}`: `-p <crate>` for each affected crate, or `--workspace` without `[scope]`.
On a push, `--all` or a widened run both name every project; an ignore-only pull request skips the gate. A changed
file outside every project widens the gate to every project unless `[scope] ignore` lists it. Give the gate `paths`
beside `projects` to list the outside files it reads instead: only those widen it and key its cache, and `[scope]
ignore` no longer applies to it. A Rust
test gate, for one:

```toml
about = "the tests of the crates this change can reach"
fix = "fix the failing test the log names"
run = "cargo nextest run {cargo-packages} --partition count:{shard}"
budget_secs = 600
projects = ["crates/*"]
shards = 4
setup = ["rust"]
```

Other keys: `[[step]]` instead of `run`, `setup` (`rust`, `node`), `needs` (`containers`, `private-names`),
`platform`, `leg` (whose `[legs.<name>]` may set `after`), `shards` and `cache`. Kept files land in
`target/gatekeeper/files/<name>/`.
