---
name: gatekeeper
description: Read, fix and rerun a failing gatekeeper gate (gatekeeper 1.16.0).
---

# gatekeeper 1.16.0

`./.gatekeeper/run check` is what CI runs and what a lane runs. A failing gate prints `FAIL  <pack>/<gate>`, its log (every non-empty line, or the first `[report] fail_lines = <n>` of `.gatekeeper/config.toml` then `… <count> more lines: <log>`; `check --fail-lines <n|all>` overrides it for one run), its `fix:` line, its log path and the command that reruns it alone.

1. Read the gate's entry in its pack file below: what it checks and how to fix it.
2. Fix the cause, never the gate: no pack file is copied into the repo or edited there.
3. Rerun the one gate: `./.gatekeeper/run check --gate <pack>/<gate>`, then `./.gatekeeper/run check`.

`./.gatekeeper/run list` prints the planned gates with their budgets and why one is skipped. A repo's own gates live in `.gatekeeper/gates/<gate>.toml` as `local/<gate>`, replace a pack's gate of the same name, and print their `fix` the same way.

With `[cache]` in `.gatekeeper/config.toml` a gate whose inputs already passed prints `cached` with the run that proved it.
A rerun of a cached pass that fails now prints `cached pass does not hold`: the gate reads a file it does not declare; add it to the gate's `paths` or set `cache = false`. `--no-cache` runs and records nothing.
A `projects` gate keeps one record per project, over that project, every project it needs and every file outside all projects that `[scope] ignore` keeps: a change reruns the projects it reaches, and the row says how many ran and how many were cached.
A sharded job keeps one record for its whole set of projects and is cached only while that set and its files are unchanged.
A lane reads and writes this host's records; `check --ci --pr N --results DIR` reads the `integration` and `pr-N` records in `DIR` and writes `pr-N`, `check --ci --push <integration> --results DIR` writes `integration`, and any other `--ci` run has the cache off.

A law is one gate file, `.gatekeeper/gates/law-<name>.toml`, its `about` the law's sentence, `run = "{tool:kani} kani -p <crate> --exact --harness <module>::<harness>"`, `setup = ["rust"]` and `paths` on every file of the repo the proof runs, a function it calls in another crate too; the proof beside that code is a `#[cfg(kani)]` module (`cfg(kani)` in the crate's `check-cfg`) whose `#[kani::proof]` calls the real function on `kani::any()` inputs and asserts the law, its `#[kani::unwind(N)]` in the proof, not the gate; `{tool:kani}` is the rust pack's pinned Kani, fetched into gatekeeper's cache with its nightly toolchain by rustup, never installed by hand; a missing harness or a broken law is red with Kani's failed check in the log, and `-Z concrete-playback --concrete-playback=print` adds the counterexample's values. Its `[law] holds = ["<glob>", …]`, the files its proof lives in, a file whose `mod` line picks them too (empty `holds` or a glob matching no file is a config error; `list` marks it `law`); it changes only with the owner's decision: `core/ratchet` compares the head with its merge base, so what only the base changed is not the PR's, and fails a change that adds, edits or deletes a law gate file, edits or deletes a file it holds at the merge base, the base or the head, or names it in `[off]`, until the owner answers your ask and a commit body carries `Law: <pack>/<gate> (#issue, q<N>)`, one line per law, clearing that law's findings only; a moved `[pin]` clears none, and a new file a glob matches needs no line.

Pin bump (drover files it when `./.gatekeeper/run pin --outdated` exits 1): run `./.gatekeeper/run pin latest`, then `./.gatekeeper/run check`; fix each new finding where the fix is in reach, else run `./.gatekeeper/run baseline <pack>/<gate>` for it (a PR that moves `[pin]` may grow a baseline, see `core/ratchet`); never add an `[off]` line without its reason. `pin --outdated` exits 2 naming a newer release its `pin` refuses: check that release, then pin it by hand with `./.gatekeeper/run pin <version>`. A pin of 1.12.x or older lists only GitLab, which has no 1.13.0 or later, so its `pin --outdated` reports up to date for ever: upgrade it once by hand as in the gatekeeper repo's `docs/pinning.md` "Upgrading from 1.12.x or older", then `pin <version>` and `pin latest` work.

The code ratchets only fall: `rust/dead-code`, `rust/complexity`, `rust/test-runner`, `ts/complexity` and `ts/knip` keep a list in `.gatekeeper/baseline/<pack>-<gate>.txt`; `core/duplication`, `core/surface`, `core/shrink-list` (`[[shrink.count]]`) and `rust/build-shape` (one count per crate, `build-shape-<crate>`) keep a ceiling, one file per lowering in `ci/ratchet/<count>.d/<date>-<n>.toml`, the lowest wins. `./.gatekeeper/run baseline <pack>/<gate>` drops a list's gone lines, or adds a lower ceiling file; a second run writes nothing. `core/ratchet` fails a change that adds a list line (including any `[[shrink.list]]` file), or edits, deletes or adds a ceiling file that is not lower, unless a commit carries `Ratchet: <pack/gate or count> <old> → <new> (#issue, q<N>)` with the owner's decision; a change that moves `[pin]` may add pack baseline lines.
`[rust.exported]` in `.gatekeeper/config.toml` names files whose `pub` items are used from outside the workspace, each `glob = "reason"`: `rust/dead-code` skips them; `[rust.machete-ignored]` names dependencies in a manifest's cargo-machete `ignored` list that are not dead (a build-dependency only `build.rs` uses), each `name = "reason"`: `rust/dead-code` does not list them, and machete's own unused-dependency finding stays. `[rust.own_process]` names integration-test targets that need their own process (`harness = false`, global env or signal state), each `name = "reason"`: `rust/build-shape` does not count them. `[core.pr_speed] allow = [{ gate = "<name>", rule = "<release|toolchain|docs-paths|npm-ci|coverage|max-budget|browser-scope|pipeline-tests>", why = "<reason>" }]` exempts a PR-head gate (or `.drover/pipelines/<name>.toml` pipeline) from one `core/pr-speed` rule (a cargo release build, a second toolchain, a `docs/` glob in a test gate's `paths`, bare `npm ci` in more than one gate, coverage, a `budget_secs` over 600s, overly broad browser paths or more than one browser smoke gate, or test/lint/coverage/bench commands in a `head`/`merge` pipeline); an entry without a `why` is a finding, an unknown `rule` a config error. `[duplication.ignore]` names more paths jscpd does not read, each `glob = "reason"`; fixtures, snapshots, vendored folders and the arch file's generated files are skipped already. `[surface] names` lists sets of the `[docs.names]` list, each set's names one count; `[surface.lines]` maps a count's name to globs whose non-blank lines it counts; no `[surface]` table counts nothing. `[[shrink.list]]` names `name`, `globs`, optional `exclude` and checked-in `list` file (unlisted matches and stale entries fail, down to zero); `[[shrink.count]]` names `name` and `run` printing a non-negative integer held under `ci/ratchet/shrink-<name>.d`. No key changes a threshold, a clone's minimum size or a step: those are the packs'.

A gate with `[select]` runs only the test files a change can reach, passed to its `run` line in place of `{files}`.
Its row prints `selected N of M test files in Xs:` with a count per rule (closure, always, readers, project-readers, widened), or `selected all M test files:` and why, then `list: target/gatekeeper/<pack>-<gate>.selection.json`.
That file names each selected file with every rule that selected it: `closure` (vitest lists its imports reaching a changed file), `always`, `reads` (its code names a changed file's path or basename, or it walks that file's project or a directory above it), `names-project`, `widened` (a deleted file's project or import specifier).
Rerun a failing test with the same command: the same tree and base select the same files.
A selection that cannot be computed fails the gate with its `.select.log`; it never runs fewer tests.
A `[select]` gate with `shards = N` writes vitest's JSON report to `{report}`; each shard selects the same list and runs its slice, split by the times in `check --timings DIR` (`<pack>-<gate>.json`), and a shard no file fell into prints `skip` and passes.

A repo's own test gate with `[timed]` names its `runner` (`nextest` or `vitest`) and the `junit` file its `run` line leaves; the line carries `{only}`, empty on the first run and the runner's own filter on a rerun. The file is deleted before each run, so its path names a file in the repo, with no link out of it, and the run leaves a regular file there, in the same folder. A report counts only as the run's own. For nextest, it carries the run id that nextest prints. For vitest, the line also carries `{junit}`, a file in a new folder for each run (`--reporter=default --reporter=junit --outputFile.junit={junit}`). Gatekeeper quotes the path for the shell, so write `{junit}` without quotes. It copies the report it read from there to `junit` and removes that folder only; `target/gatekeeper` is in the repo, with no link out of it. So the line leaves the runner's output in the gate's log and does not send it elsewhere. Overlapping checks run one `[timed]` gate at a time; what a run leaves in its process group is killed when its line ends.
Each test has `[tests] budget_secs` in `.gatekeeper/config.toml` (default 2): a test over it that the change adds or edits runs twice more and fails at its fastest in CI, listed or not; on a lane's host it is a warning. A test over it that the change does not touch is a warning everywhere (`warn: over N s, listed` or `not listed`) and runs once: host load decides which untouched tests run slow.
The tests a change touches run three times; runs that differ are a `flaky` finding.
The slow list is the gate's baseline file, `.gatekeeper/baseline/local-<gate>.txt`, written by `./.gatekeeper/run baseline local/<gate>`; it only shrinks, and a listed test under half the budget fails the gate until the same command drops it.
A test that failed, then passed on a rerun on the integration branch gets an entry in `ci/tests/flaky.d/<slug>.toml` (`test`, `since`, `sha`, `issue`): for 7 days its failures are warnings, then `core/test-health` fails until the test is fixed or deleted and the entry with it.
A gate with `[coverage]` (`tool` is `llvm-cov` or `vitest`, `summary` the file its line leaves) gives `needs = ["coverage"]`: CI runs it, and it fails more than 0.1 point under the integration branch's number. A deliberate drop is a file in `ci/tests/coverage.d/<date>-<gate>-<floor>.toml` (`gate`, `floor`, `why`) whose commit carries a `Coverage:` trailer.
`[tests] soak` names whole test files that run only in a gate with `when = "nightly"`, in a `check --nightly` run; a soak file's test in a timed gate's JUnit file fails that gate.
`[tests] test`, `src` and `exclude` override which lines `core/test-health` counts as test and as src. Its ceiling is one file per change in `ci/tests/ratio.d/<date>-<hundredths>.toml`, and `./.gatekeeper/run baseline core/test-health` adds a lower one. A raise is the owner's decision: a new file with `ceiling = 1.20` and `raise = 1` (the next raise is 2), and a commit in the PR that carries `Ratchet: test-health <old> → <new> (#issue, q<N>)` with the ceiling in force and the new one. From then on only files with the newest `raise` count, the lowest of them wins, and `baseline` writes that `raise` into each lower file.

A run is `lane` unless the caller passes `check --ci`; a lane never asserts a time (perf, soak, bench and wall-clock limits are CI's), and a gate over its `budget_secs` fails only in a `--ci` run whose `target/` held an earlier run's output (a warm cache): a cold `--ci` run and a lane print `slow`.
A gate that measures time gives `needs = ["quiet-host"]`: a lane's host skips it with `CI only on a lane's host: needs a quiet host`, and CI runs it.
A test inside an ordinary gate reads `GATEKEEPER_HOST`, `lane` or `ci`: on `lane` it asserts the outcome and prints the time, on `ci` it asserts the limit too.

## Packs

- [core](packs/core.md): the rules file, arch-check, actionlint, the dependency list
- [rust](packs/rust.md): fmt, clippy with the shared lints, cargo-deny, the banned-API fixtures
- [swift](packs/swift.md): the prebuilt anti-slop-swift, warnings as errors under GATEKEEPER_STRICT=1, the raw colour and size lint
- [ts](packs/ts.md): tsc strict, oxlint with the bans and the anti-slop rules, knip's unused-code ratchet
- [supabase](packs/supabase.md): the migration files' names, order and policy rule, and pgTAP on a local stack (CI only on a lane's host)

## Pinned tools

A gate's `run` line names one as `{tool:<name>}`: gatekeeper fetches it by version, checks its sha256 and puts the cached path there, on a lane's host and in CI alike. A tool with no upstream binary is built once per version by gatekeeper's `tools` pipeline; never build it from source in a repo's CI.

- `actionlint` 1.7.12
- `farrier` git-04d7a80, built by gatekeeper for x86_64-unknown-linux-gnu, aarch64-unknown-linux-gnu, aarch64-apple-darwin (`bin/farrier`)
- `jscpd` 5.4.3
- `libde265` 1.0.16, built by gatekeeper for x86_64-unknown-linux-gnu, aarch64-unknown-linux-gnu, aarch64-apple-darwin (`lib/pkgconfig/libde265.pc`)
- `sqlx-cli` 0.8.6, built by gatekeeper for x86_64-unknown-linux-gnu, aarch64-unknown-linux-gnu, aarch64-apple-darwin (`bin/sqlx`)
- `cargo-deny` 0.22.0
- `cargo-llvm-cov` 0.9.2
- `cargo-machete` 0.10.1
- `cargo-nextest` 0.9.152
- `kani` 0.68.0
- `supabase` 3.2.0
- `anti-slop-swift` 1.0.0, built by gatekeeper for aarch64-apple-darwin (`bin/anti-slop`)
- `knip` 6.47.0
- `oxlint` 1.94.0
