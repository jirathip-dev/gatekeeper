# core/pr-speed: what a failure looks like

Each case is one change on the pack's fixture repo. `gatekeeper selftest` runs every case and fails unless the gate fails on it printing the line shown, so these examples cannot go stale.

## allow-without-why

Writes `.gatekeeper/config.toml`:

```
packs = ["core"]
integration = "main"
pin = "checkout"

[core.pr_speed]
allow = [{ gate = "bench", rule = "release", why = " " }]
```

Writes `.gatekeeper/gates/bench.toml`:

```
about = "bench gate"
fix = "none"
budget_secs = 60
run = "cargo build --release"
```

The gate fails and its log prints `.gatekeeper/config.toml: [core.pr_speed] allow bench release has no why`.

Fix: move release, perf, soak and second-toolchain steps to when = "nightly", drop docs/ globs from a test gate's paths, install npm once in a step cached on the lockfile hash; a gate that must keep one goes in [core.pr_speed] allow with its gate, rule and why. Rerun: `./.gatekeeper/run check --gate core/pr-speed`

## docs-paths-allowed

Writes `.gatekeeper/config.toml`:

```
packs = ["core"]
integration = "main"
pin = "checkout"

[core.pr_speed]
allow = [{ gate = "e2e", rule = "docs-paths", why = "web/docs holds the pages the e2e tests open" }]
```

Writes `.gatekeeper/gates/e2e.toml`:

```
about = "e2e gate"
fix = "none"
budget_secs = 60
paths = ["web/**", "web/docs/**"]
run = "npx playwright test"
```

The gate passes.

## docs-paths-no-tests

Writes `.gatekeeper/gates/links.toml`:

```
about = "links gate"
fix = "none"
budget_secs = 60
paths = ["docs/**"]
run = "sh gen.sh"
```

The gate passes.

## docs-paths-on-tests

Writes `.gatekeeper/gates/unit.toml`:

```
about = "unit gate"
fix = "none"
budget_secs = 60
paths = ["src/**", "docs/**"]
run = "cargo nextest run --workspace"
```

The gate fails and its log prints `.gatekeeper/gates/unit.toml: a docs/ glob in paths of a gate that runs tests`.

Fix: move release, perf, soak and second-toolchain steps to when = "nightly", drop docs/ globs from a test gate's paths, install npm once in a step cached on the lockfile hash; a gate that must keep one goes in [core.pr_speed] allow with its gate, rule and why. Rerun: `./.gatekeeper/run check --gate core/pr-speed`

## npm-ci-allowed

Writes `.gatekeeper/config.toml`:

```
packs = ["core"]
integration = "main"
pin = "checkout"

[core.pr_speed]
allow = [{ gate = "lint", rule = "npm-ci", why = "lint runs on another host with its own node_modules" }]
```

Writes `.gatekeeper/gates/lint.toml`:

```
about = "lint gate"
fix = "none"
budget_secs = 60
run = "npm ci && npx oxlint"
```

Writes `.gatekeeper/gates/unit.toml`:

```
about = "unit gate"
fix = "none"
budget_secs = 60
run = "npm ci && npx vitest run"
```

The gate passes.

## npm-ci-once

Writes `.gatekeeper/gates/lint.toml`:

```
about = "lint gate"
fix = "none"
budget_secs = 60
run = "npx oxlint"
```

Writes `.gatekeeper/gates/unit.toml`:

```
about = "unit gate"
fix = "none"
budget_secs = 60
run = "npm ci && npx vitest run"
```

The gate passes.

## npm-ci-twice

Writes `.gatekeeper/gates/lint.toml`:

```
about = "lint gate"
fix = "none"
budget_secs = 60
run = "npm ci && npx oxlint"
```

Writes `.gatekeeper/gates/unit.toml`:

```
about = "unit gate"
fix = "none"
budget_secs = 60
run = "npm ci && npx vitest run"
```

The gate fails and its log prints `.gatekeeper/gates/lint.toml, .gatekeeper/gates/unit.toml: bare npm ci in 2 PR-head gates`.

Fix: move release, perf, soak and second-toolchain steps to when = "nightly", drop docs/ globs from a test gate's paths, install npm once in a step cached on the lockfile hash; a gate that must keep one goes in [core.pr_speed] allow with its gate, rule and why. Rerun: `./.gatekeeper/run check --gate core/pr-speed`

## release-allowed

Writes `.gatekeeper/config.toml`:

```
packs = ["core"]
integration = "main"
pin = "checkout"

[core.pr_speed]
allow = [{ gate = "bench", rule = "release", why = "the PR head measures the release binary size" }]
```

Writes `.gatekeeper/gates/bench.toml`:

```
about = "bench gate"
fix = "none"
budget_secs = 60
run = "cargo nextest run --profile release"
```

The gate passes.

## release-nightly

Writes `.gatekeeper/gates/bench.toml`:

```
about = "bench gate"
fix = "none"
budget_secs = 60
when = "nightly"
run = "cargo build --release --locked"
```

The gate passes.

## release-on-pr

Writes `.gatekeeper/gates/bench.toml`:

```
about = "bench gate"
fix = "none"
budget_secs = 60
run = "cargo build --release --locked"
```

The gate fails and its log prints `.gatekeeper/gates/bench.toml: a cargo release build on the PR head`.

Fix: move release, perf, soak and second-toolchain steps to when = "nightly", drop docs/ globs from a test gate's paths, install npm once in a step cached on the lockfile hash; a gate that must keep one goes in [core.pr_speed] allow with its gate, rule and why. Rerun: `./.gatekeeper/run check --gate core/pr-speed`

## toolchain-allowed

Writes `.gatekeeper/config.toml`:

```
packs = ["core"]
integration = "main"
pin = "checkout"

[core.pr_speed]
allow = [{ gate = "msrv", rule = "toolchain", why = "a published library whose MSRV breaks users on every PR" }]
```

Writes `.gatekeeper/gates/msrv.toml`:

```
about = "msrv gate"
fix = "none"
budget_secs = 60
run = "RUSTUP_TOOLCHAIN=1.80 cargo check --workspace"
```

The gate passes.

## toolchain-nightly

Writes `.gatekeeper/gates/msrv.toml`:

```
about = "msrv gate"
fix = "none"
budget_secs = 60
when = "nightly"
run = "RUSTUP_TOOLCHAIN=stable cargo check --workspace"
```

The gate passes.

## toolchain-on-pr

Writes `.gatekeeper/gates/msrv.toml`:

```
about = "msrv gate"
fix = "none"
budget_secs = 60
run = "cargo +1.80 check --workspace"
```

The gate fails and its log prints `.gatekeeper/gates/msrv.toml: a second toolchain`.

Fix: move release, perf, soak and second-toolchain steps to when = "nightly", drop docs/ globs from a test gate's paths, install npm once in a step cached on the lockfile hash; a gate that must keep one goes in [core.pr_speed] allow with its gate, rule and why. Rerun: `./.gatekeeper/run check --gate core/pr-speed`
