# The rust pack

fmt, clippy with the shared lints, cargo-deny, the banned-API fixtures

## rust/bans

the 12 clippy denies, unsafe_code forbid and pedantic warn are in [workspace.lints] and in any crate's own [lints]; clippy refuses each banned-API file under them

1. A crate named in `[rust] unsafe_crates` of `.gatekeeper/config.toml` (e.g. `unsafe_crates = ["gpu"]`) may set `unsafe_code` to allow, warn or deny; every other crate stays at forbid.
2. A named crate states its lints in its own `[lints]` table, not `workspace = true`: the 12 clippy denies, pedantic warn and `clippy::undocumented_unsafe_blocks = "deny"`.
3. Each `unsafe {` in a named crate has a `// SAFETY:` comment on its line or in the comment lines right above it.
4. A name that is no workspace member is a finding.

- fix: put the lint back at the floor's level; a crate that needs unsafe is named in [rust] unsafe_crates with its own [lints] denying clippy::undocumented_unsafe_blocks and a // SAFETY: line over each unsafe block; a floor that is wrong is changed in gatekeeper
- budget: 30s
- cached: yes
- rerun: `./.gatekeeper/run check --gate rust/bans`
- what a failure looks like: [rust-bans](../examples/rust-bans.md)

## rust/build-shape

each crate builds at most one integration-test binary (tests/*.rs, tests/*/main.rs and [[test]] targets, autotests = false respected), or no more than its ceiling, no dev or test profile enables LTO, and the root Cargo.toml keeps dev and test debug info at most line tables ([profile.dev] debug = "line-tables-only", false, 0 or "none"; [profile.test] never above it) and none for dependencies ([profile.dev.package."*"] debug = false)

- fix: fold the crate's tests into one harness: set autotests = false in its [package], one tests/<name>/main.rs with a mod per area and a shared support module, one [[test]] target (the finding names this for a crate over 4 binaries); a target that needs its own process (harness = false, global env or signal state) goes under [rust.own_process] with its reason; once the count falls, lower the ceiling: ./.gatekeeper/run baseline rust/build-shape; drop lto from [profile.dev] and [profile.test]; set debug = "line-tables-only" in [profile.dev] and debug = false in [profile.dev.package."*"] and drop debug from [profile.test]; a repo that needs full dev debug info (firmware debugged over JTAG) sets [rust] full_dev_debug = "<reason>" instead
- budget: 10s
- cached: yes
- rerun: `./.gatekeeper/run check --gate rust/build-shape`
- what a failure looks like: [rust-build-shape](../examples/rust-build-shape.md)

## rust/clippy

clippy with the repo's lints (pedantic and the bans), -D warnings, the pack's clippy.toml by reference; tests may unwrap, panic, index and print

- fix: return the error; only tests may unwrap, panic, index or print; never allow a pedantic lint to pass
- budget: 180s
- cached: yes
- rerun: `./.gatekeeper/run check --gate rust/clippy`
- what a failure looks like: [rust-clippy](../examples/rust-clippy.md)

## rust/complexity

one more clippy pass with too_many_lines (over 60) and cognitive_complexity (over 25) forced on through every allow: no function over a threshold beyond the baseline

- fix: split the function the line names; an allow does not hide it; once one is fixed, shrink the list: ./.gatekeeper/run baseline rust/complexity
- budget: 180s
- cached: yes
- rerun: `./.gatekeeper/run check --gate rust/complexity`
- what a failure looks like: [rust-complexity](../examples/rust-complexity.md)

## rust/dead-code

pinned cargo-machete and the pub scan: no unused dependency, no machete ignore, no pub item that no other crate names, that only tests name, or a type nothing names, beyond the baseline

- fix: write pub(crate), and the compiler then says whether it is dead; delete an unused dependency or its machete ignore; a crate others build against goes under [rust.exported] with its reason; once one is fixed, shrink the list: ./.gatekeeper/run baseline rust/dead-code
- budget: 60s
- cached: yes
- rerun: `./.gatekeeper/run check --gate rust/dead-code`
- what a failure looks like: [rust-dead-code](../examples/rust-dead-code.md)

## rust/deny

deny.toml holds the floor (yanked, duplicates, wildcards, unknown sources denied; shared licences), then cargo deny check

- fix: deny what the floor denies, pin the dependency to a version, or drop the crate whose licence is outside the list
- budget: 20s
- cached: no, cache = false
- rerun: `./.gatekeeper/run check --gate rust/deny`
- what a failure looks like: [rust-deny](../examples/rust-deny.md)

## rust/doctest

cargo test --doc runs the doc comments' code blocks, which nextest skips; a repo's own doctest gate replaces it

- fix: fix the doc example the log names, or fence a block that is no Rust as text
- budget: 120s
- cached: yes
- rerun: `./.gatekeeper/run check --gate rust/doctest`
- what a failure looks like: [rust-doctest](../examples/rust-doctest.md)

## rust/fmt

cargo fmt --check under the repo's rustfmt.toml

- fix: run cargo fmt --all and commit the result
- budget: 10s
- cached: yes
- rerun: `./.gatekeeper/run check --gate rust/fmt`
- what a failure looks like: [rust-fmt](../examples/rust-fmt.md)

## rust/fuzz

nightly only, off until the repo's config has [rust.fuzz]: every committed crash input replays clean, then one cargo-fuzz target a night, picked by date over the sorted list, fuzzes from its committed corpus with a fixed seed for cap_secs (default 300)

1. Turn it on in `.gatekeeper/config.toml` with `[rust.fuzz]`: optional `dir` (the cargo-fuzz folder, default `fuzz`), `targets` (default the stems of `<dir>/fuzz_targets/*.rs`) and `cap_secs` (default 300; a longer cap needs `[budgets] "rust/fuzz"`); it runs only with `check --nightly`.
2. Commit the seed corpus under `<dir>/corpus/<target>/` (read only: new entries go to scratch) and each minimized crash input under `<dir>/crashes/<target>/`; every one replays first and one that still crashes is red; a folder under `<dir>/crashes/` that holds inputs (a `.gitkeep` is not one) but matches no target (renamed, removed, or left out of `targets`) is red: move the inputs to the target's new name, or delete them on purpose with the target; a new crash is minimized with `cargo fuzz tmin`, kept as the gate file `target/fuzz-crashes/<target>/<name>`, and is red.
3. The gate installs nothing: the host's owner runs `rustup toolchain install nightly --profile minimal` and `cargo install cargo-fuzz --locked`; a missing one is a finding naming its command.

- fix: a crash input that still crashes, or a new one kept under target/fuzz-crashes/<target>/, names the bug: fix it and commit the minimized input under <dir>/crashes/<target>/ so every night replays it; a crash folder that matches no target never replays: move its inputs to the target's new name, or delete them on purpose with the target; a missing tool is installed on the host by its owner with the command the log names, never by the gate
- budget: 600s
- cached: no, keeps files
- rerun: `./.gatekeeper/run check --gate rust/fuzz`
- what a failure looks like: [rust-fuzz](../examples/rust-fuzz.md)

## rust/mutants

weekly, off until the repo's config has [rust.mutants]: cargo-mutants on its paths, capped at cap_secs (default 2700); a surviving mutant not in .gatekeeper/baseline/rust-mutants.txt is red, and a listed one tests now kill is red until its line goes

1. Turn it on in `.gatekeeper/config.toml` with `[rust.mutants]`: `paths` (globs from the repo root, each passed to cargo-mutants as `--file`) and optional `cap_secs` (default 2700; a cap over the gate's 3600 s budget needs `[budgets] "rust/mutants"`); it runs in `check --nightly` on Sundays only, or any day with `check --nightly --gate rust/mutants`; at the cap the run is killed with all its cargo children and is red, and an unfinished run never judges or shrinks the list.
2. The gate installs nothing: the host's owner runs `cargo install cargo-mutants --locked --version 27.1.0` (the pinned version: mutant names come from it); a missing or other version is a finding naming that command.
3. List today's survivors once with `./.gatekeeper/run baseline rust/mutants` in the PR that moves the pin; each line is `file: mutant` without its line and column, twins numbered `#2`, `#3`; from then the list only shrinks: delete a line a test now kills, or rerun `baseline rust/mutants`.

- fix: a new survivor names code no test checks: add a test that fails under that mutant; a stale line goes from .gatekeeper/baseline/rust-mutants.txt (delete it, or ./.gatekeeper/run baseline rust/mutants); a missing tool is installed on the host by its owner with the command the log names, never by the gate
- budget: 3600s
- cached: yes
- rerun: `./.gatekeeper/run check --gate rust/mutants`
- what a failure looks like: [rust-mutants](../examples/rust-mutants.md)

## rust/proptest-nightly

rust/proptest's property tests in check --ci --nightly with [rust.proptest] nightly_cases new cases (default 10000), the same fixed seed, each committed .proptest-regressions file replayed first; on in a repo with [rust.proptest]

- fix: fix the code or the property the log names; a failure found on new cases is saved in a .proptest-regressions file beside its test: commit it, so every run replays it first
- budget: 1800s
- cached: yes
- rerun: `./.gatekeeper/run check --gate rust/proptest-nightly`
- what a failure looks like: [rust-proptest-nightly](../examples/rust-proptest-nightly.md)

## rust/proptest

the property tests (test names holding prop) on cargo nextest with a fixed seed: each committed .proptest-regressions file replayed first, then [rust.proptest] cases new cases (default 256); on in a repo with [rust.proptest], run when a change touches its paths

1. Turned on by `[rust.proptest]` in `.gatekeeper/config.toml`: `paths` (the files whose change runs this gate, e.g. `paths = ["crates/core/**"]`), optional `cases` (default 256) and `nightly_cases` (rust/proptest-nightly, default 10000); without the table neither gate runs.
2. The setup PR: that table, proptest as a dev-dependency of each crate with properties (`proptest = "1"`), each property's test name holding `prop` (`fn prop_round_trips`, or a `mod props`), and the gatekeeper pin bumped to a release with this gate.
3. Both tiers seed proptest with `PROPTEST_RNG_SEED=0`, the same cases each run, and replay each committed `.proptest-regressions` file first (`PROPTEST_CASES=0`): a failing replay fails the gate before any new case runs.
4. Nothing to install on the host: proptest builds as a dev-dependency and cargo-nextest is a pinned tool.

- fix: fix the code or the property the log names; a failure found on new cases is saved in a .proptest-regressions file beside its test: commit it, so every run replays it first
- budget: 120s
- cached: yes
- rerun: `./.gatekeeper/run check --gate rust/proptest`
- what a failure looks like: [rust-proptest](../examples/rust-proptest.md)

## rust/test-runner

the tests run on cargo nextest run, never plain cargo test, in a gate's run line or a repo script it calls (one level deep, named script:line), and a crate whose doc comments hold a Rust code block has a gate running cargo test --doc

- fix: run the tests with {tool:cargo-nextest} nextest run (the pack's rust/test) and the doctests with cargo test --doc --workspace (the pack's rust/doctest), or drop the repo's own gate of that name; a repo that cannot move yet lists today's findings: ./.gatekeeper/run baseline rust/test-runner, and drops each once fixed
- budget: 5s
- cached: yes
- rerun: `./.gatekeeper/run check --gate rust/test-runner`
- what a failure looks like: [rust-test-runner](../examples/rust-test-runner.md)

## rust/test

cargo nextest runs the workspace's tests, a process per test, under the pack's gatekeeper profile; a repo's own test gate replaces it

- fix: fix the failing or slow test the log names
- budget: 300s
- cached: yes
- rerun: `./.gatekeeper/run check --gate rust/test`
- what a failure looks like: [rust-test](../examples/rust-test.md)
