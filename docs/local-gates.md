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

## Law and Kani execution evidence

A check that plans a `[law]` gate or a Kani command adds `proofs.schema = 1` to
`target/gatekeeper/report.json`. The `proofs.head` field is the full Git commit only when both ends of
the run see the same clean checkout, including untracked files. A dirty or unavailable checkout gives
`null`. Older reports and checks without proof gates may omit `proofs`.

Each relevant gate keeps its `id`, `outcome`, cache provenance and job shard. Its `proof` object adds
`law`, `kani`, `nightly`, `status` and `harnesses`. A successful non-Kani law command is `passed`.
A Kani run is `verified` only for a successful gate with distinct harness names, a success per harness
and matching nonempty summaries. `empty` means no harness was seen. `incomplete` covers inconsistent
or unsupported output, unreadable logs and a mix of fresh and cached projects. `failed`, `skipped`,
`disabled` and `cached` never establish fresh execution. Names on a failed run describe selection only.

Use `{tool:kani}`, a `kani` tool step, `cargo kani` or `cargo-kani` so the runner can identify the command.
The runner reads the standard verifier output, retaining only Rust identifiers in evidence. A script that
hides the tool or its output cannot establish Kani coverage. The evidence is advisory. It changes neither
the gate exit status nor the approval requirements for a law change. Preserve each report
before the next check replaces it. Keep fast and nightly runs separate.
