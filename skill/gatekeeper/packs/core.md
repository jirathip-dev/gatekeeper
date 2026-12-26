# The core pack

the rules file, arch-check, actionlint, the dependency list

## core/actionlint

pinned actionlint on .github/workflows/

- fix: fix the workflow at the line actionlint names
- budget: 5s
- cached: yes
- rerun: `./.gatekeeper/run check --gate core/actionlint`
- what a failure looks like: [core-actionlint](../examples/core-actionlint.md)

## core/arch

the layers, bans, seams, sizes, frozen and generated files and comments in .drover/arch.toml

- fix: follow the rule the finding names; rerun the generator, never hand-edit a generated file
- budget: 45s
- cached: yes
- rerun: `./.gatekeeper/run check --gate core/arch`
- what a failure looks like: [core-arch](../examples/core-arch.md)

## core/deps

every direct dependency of Cargo.toml, package.json and Package.swift (with their workspaces) is listed with a reason in .gatekeeper/deps.toml; a PR grows Cargo.lock, pnpm-lock.yaml and Package.resolved by at most the file's `growth` packages

1. Crypto, TLS, signatures and parsers of files from outside are never written in-house: use a proven library.
2. Small glue with no hostile input is written in-house.
3. Tools (linters, checkers) are used as they are, pinned and checksummed, never forked.
4. Build frameworks are not added where gatekeeper already does the job.
5. To add a dependency: ask the owner first; then list it in .gatekeeper/deps.toml with its one-line reason; if the lockfiles grow by more than the file's `growth`, add `Deps: #<issue> <the owner's answer>` to a commit message. Lowering `growth` is free; a raise counts only from the next PR.

- fix: ask the owner before you add a dependency; then list it with its reason, drop a stale entry, and for growth over the limit put `Deps: #<issue> <the owner's answer>` in a commit message
- budget: 5s
- cached: no, cache = false
- rerun: `./.gatekeeper/run check --gate core/deps`
- what a failure looks like: [core-deps](../examples/core-deps.md)

## core/docs

docs and agent text name real paths, links and names; agent text is generated

- fix: make the doc true: correct the path, link or name, or rerun the generator; a listed hit you fixed leaves with ./.gatekeeper/run baseline core/docs
- budget: 10s
- cached: no, cache = false
- rerun: `./.gatekeeper/run check --gate core/docs`
- what a failure looks like: [core-docs](../examples/core-docs.md)

## core/duplication

pinned jscpd 5 with the pack's settings (a clone is 100 tokens and 10 lines): its duplicated lines under the lowest ceiling in ci/ratchet/duplication.d, a ceiling that only falls

- fix: move the copied block into one function both places call; a count a whole step under its ceiling turns the ratchet: ./.gatekeeper/run baseline core/duplication adds a lower file. A ceiling file is never edited or deleted
- budget: 60s
- cached: yes
- rerun: `./.gatekeeper/run check --gate core/duplication`
- what a failure looks like: [core-duplication](../examples/core-duplication.md)

## core/hygiene

the tree, the PR's commit messages and its body against the private-names list

- fix: take the name out where the hit points; CI passes the private-names secret, a private repo turns this gate off with a reason
- budget: 5s
- cached: no, cache = false
- rerun: `./.gatekeeper/run check --gate core/hygiene`
- what a failure looks like: [core-hygiene](../examples/core-hygiene.md)

## core/pin

every gatekeeper workflow call names the commit and version of the pinned release, passes each secret by name, and .gatekeeper/run is that release's wrapper

- fix: run ./.gatekeeper/run pin <version>, never edit the pin by hand; pass each secret by name, never secrets: inherit
- budget: 1s
- cached: yes
- rerun: `./.gatekeeper/run check --gate core/pin`
- what a failure looks like: [core-pin](../examples/core-pin.md)

## core/pr-body

the PR body names the head, has `## For humans`, has no "Generated with" line

- fix: edit the PR body: name the pushed head sha, add a `## For humans` section, drop the "Generated with" line
- budget: 2s
- cached: no, cache = false
- rerun: `./.gatekeeper/run check --gate core/pr-body`
- what a failure looks like: [core-pr-body](../examples/core-pr-body.md)

## core/pr-speed

the repo's PR-head gates stay fast (no cargo release build, no second toolchain, no test run on a docs change, bare npm ci in one gate at most, no coverage, no budget over 600s, at most one scoped browser smoke gate) and .drover/pipelines/ runs no code checks or tests on head/merge

- fix: move release, perf, soak, coverage, over-600s, extra browser and second-toolchain steps to when = "nightly", drop docs/ globs from a test gate's paths, scope browser paths to UI/server/web/assets, install npm once in a step cached on the lockfile hash, and move pipeline tests/lints into .gatekeeper/gates/ (.drover/pipelines/ is for release, promotion, deploy and ops only); a gate or pipeline that must keep one goes in [core.pr_speed] allow with its gate, rule and why
- budget: 5s
- cached: no, cache = false
- rerun: `./.gatekeeper/run check --gate core/pr-speed`
- what a failure looks like: [core-pr-speed](../examples/core-pr-speed.md)

## core/ratchet

since the branch left its base, no pack gate's baseline list grew (an entry that moved with its function to another file is no growth), unless a commit carries its Ratchet: trailer or the change moves [pin]; no law gate, file it holds or [off] entry for it changed, unless a commit carries its Law: trailer

- fix: fix the new finding instead of listing it; a raise is the owner's decision, its commit carries `Ratchet: <pack/gate> <old> → <new> (#issue, q<N>)`; a law changes with the owner's decision, its commit carries `Law: <pack>/<gate> (#issue, q<N>)`
- budget: 5s
- cached: no, cache = false
- rerun: `./.gatekeeper/run check --gate core/ratchet`
- what a failure looks like: [core-ratchet](../examples/core-ratchet.md)

## core/rules

every active check in .drover/rules.md passes, each rule names its enforcer, and the file is at most 30 lines; writes checks.json for drover's lesson lane

- fix: fix what the named check reports, delete the rules a check now enforces, or retire the check in a lesson PR
- budget: 5s
- cached: yes
- rerun: `./.gatekeeper/run check --gate core/rules`
- what a failure looks like: [core-rules](../examples/core-rules.md)

## core/shrink-list

each [[shrink.list]] file matches its checked-in list (no new file, no stale entry), and each [[shrink.count]] command's integer stays under ci/ratchet/shrink-<name>.d, falling down to zero

- fix: delete the new file or stale entry (./.gatekeeper/run baseline core/shrink-list shrinks a list and lowers a count); a raise needs `Ratchet: shrink-<name> <old> → <new> (#issue, q<N>)`
- budget: 30s
- cached: no, cache = false
- rerun: `./.gatekeeper/run check --gate core/shrink-list`
- what a failure looks like: [core-shrink-list](../examples/core-shrink-list.md)

## core/surface

each [surface] count, a set of the docs gate's names list or the non-blank lines of a glob list, under the lowest ceiling in ci/ratchet/surface-<count>.d, a ceiling that only falls

- fix: remove the new name or line, or one old one; a count a whole step under its ceiling turns the ratchet: ./.gatekeeper/run baseline core/surface adds a lower file. A raise needs the owner's decision in a `Ratchet: surface-<count> <old> → <new> (#issue, q<N>)` trailer
- budget: 10s
- cached: no, cache = false
- rerun: `./.gatekeeper/run check --gate core/surface`
- what a failure looks like: [core-surface](../examples/core-surface.md)

## core/test-health

the test-to-src line ratio under the ceiling in ci/tests/ratio.d, one that only falls unless the owner approves a raise; each flaky entry in ci/tests/flaky.d names its issue and is inside its 7 days

- fix: delete tests or test code; a ratio a whole step under its ceiling turns the ratchet: ./.gatekeeper/run baseline core/test-health adds a lower file. A ceiling file is never edited or deleted; a raise is the owner's decision: a new file with `ceiling = <new>` and `raise = <n>` (1 for the first raise, then 2), and a commit that carries `Ratchet: test-health <old> → <new> (#issue, q<N>)`
- budget: 5s
- cached: no, cache = false
- rerun: `./.gatekeeper/run check --gate core/test-health`
- what a failure looks like: [core-test-health](../examples/core-test-health.md)

## core/test-sleeps

no sleep or wall-clock read in a test line, by the patterns in the core pack's test-sleeps.toml; soak files are exempt

- fix: wait on the event, a channel or a fake clock instead; a perf or timing test moves into a [tests] soak file. Existing hits: ./.gatekeeper/run baseline core/test-sleeps, a list that only shrinks
- budget: 5s
- cached: no, cache = false
- rerun: `./.gatekeeper/run check --gate core/test-sleeps`
- what a failure looks like: [core-test-sleeps](../examples/core-test-sleeps.md)
