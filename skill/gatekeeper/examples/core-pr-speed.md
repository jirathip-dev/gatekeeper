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

Fix: move release, perf, soak, coverage, over-600s, extra browser and second-toolchain steps to when = "nightly", drop docs/ globs from a test gate's paths, scope browser paths to UI/server/web/assets, install npm once in a step cached on the lockfile hash, and move pipeline tests/lints into .gatekeeper/gates/ (.drover/pipelines/ is for release, promotion, deploy and ops only); a gate or pipeline that must keep one goes in [core.pr_speed] allow with its gate, rule and why. Rerun: `./.gatekeeper/run check --gate core/pr-speed`

## browser-scope-allowed

Writes `.gatekeeper/config.toml`:

```
packs = ["core"]
integration = "main"
pin = "checkout"

[core.pr_speed]
allow = [{ gate = "chrome", rule = "browser-scope", why = "Chrome and WebKit cover distinct engines on every PR" }]
```

Writes `.gatekeeper/gates/chrome.toml`:

```
about = "chrome gate"
fix = "none"
budget_secs = 300
paths = ["web/**"]
run = "scripts/chrome.sh cargo nextest run --test ui"
```

Writes `.gatekeeper/gates/webkit.toml`:

```
about = "webkit gate"
fix = "none"
budget_secs = 300
paths = ["web/**"]
run = "scripts/webkit.sh cargo nextest run --test ui"
```

The gate passes.

## browser-scope-broad-paths

Writes `.gatekeeper/gates/ui.toml`:

```
about = "ui gate"
fix = "none"
budget_secs = 300
paths = ["crates/**", "web/**"]
run = "scripts/chrome.sh cargo nextest run --test ui"
```

The gate fails and its log prints `.gatekeeper/gates/ui.toml: browser gate on the PR head has overly broad paths`.

Fix: move release, perf, soak, coverage, over-600s, extra browser and second-toolchain steps to when = "nightly", drop docs/ globs from a test gate's paths, scope browser paths to UI/server/web/assets, install npm once in a step cached on the lockfile hash, and move pipeline tests/lints into .gatekeeper/gates/ (.drover/pipelines/ is for release, promotion, deploy and ops only); a gate or pipeline that must keep one goes in [core.pr_speed] allow with its gate, rule and why. Rerun: `./.gatekeeper/run check --gate core/pr-speed`

## browser-scope-one-on-pr

Writes `.gatekeeper/gates/chrome-full.toml`:

```
about = "chrome full gate"
fix = "none"
budget_secs = 600
when = "nightly"
paths = ["crates/**", "web/**"]
run = "scripts/chrome.sh cargo nextest run --test ui"
```

Writes `.gatekeeper/gates/webkit-smoke.toml`:

```
about = "webkit smoke gate"
fix = "none"
budget_secs = 300
paths = ["web/**", "assets/**", "crates/server/**"]
run = "scripts/webkit.sh cargo nextest run --test ui"
```

The gate passes.

## browser-scope-two-on-pr

Writes `.gatekeeper/gates/chrome.toml`:

```
about = "chrome gate"
fix = "none"
budget_secs = 300
paths = ["web/**", "assets/**"]
run = "scripts/chrome.sh cargo nextest run --test ui"
```

Writes `.gatekeeper/gates/webkit.toml`:

```
about = "webkit gate"
fix = "none"
budget_secs = 300
paths = ["web/**", "assets/**"]
run = "scripts/webkit.sh cargo nextest run --test ui"
```

The gate fails and its log prints `.gatekeeper/gates/chrome.toml, .gatekeeper/gates/webkit.toml: 2 browser gates on the PR head (at most 1 smoke gate)`.

Fix: move release, perf, soak, coverage, over-600s, extra browser and second-toolchain steps to when = "nightly", drop docs/ globs from a test gate's paths, scope browser paths to UI/server/web/assets, install npm once in a step cached on the lockfile hash, and move pipeline tests/lints into .gatekeeper/gates/ (.drover/pipelines/ is for release, promotion, deploy and ops only); a gate or pipeline that must keep one goes in [core.pr_speed] allow with its gate, rule and why. Rerun: `./.gatekeeper/run check --gate core/pr-speed`

## coverage-allowed

Writes `.gatekeeper/config.toml`:

```
packs = ["core"]
integration = "main"
pin = "checkout"

[core.pr_speed]
allow = [{ gate = "coverage", rule = "coverage", why = "tiny crate whose coverage runs in 5s" }]
```

Writes `.gatekeeper/gates/coverage.toml`:

```
about = "coverage gate"
fix = "none"
budget_secs = 60
run = "npx vitest run --coverage"
```

The gate passes.

## coverage-nightly

Writes `.gatekeeper/gates/coverage.toml`:

```
about = "coverage gate"
fix = "none"
budget_secs = 900
when = "nightly"
run = "cargo llvm-cov --workspace"
```

The gate passes.

## coverage-on-pr

Writes `.gatekeeper/gates/coverage.toml`:

```
about = "coverage gate"
fix = "none"
budget_secs = 60
run = "cargo llvm-cov --workspace"
```

The gate fails and its log prints `.gatekeeper/gates/coverage.toml: coverage on the PR head`.

Fix: move release, perf, soak, coverage, over-600s, extra browser and second-toolchain steps to when = "nightly", drop docs/ globs from a test gate's paths, scope browser paths to UI/server/web/assets, install npm once in a step cached on the lockfile hash, and move pipeline tests/lints into .gatekeeper/gates/ (.drover/pipelines/ is for release, promotion, deploy and ops only); a gate or pipeline that must keep one goes in [core.pr_speed] allow with its gate, rule and why. Rerun: `./.gatekeeper/run check --gate core/pr-speed`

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

Fix: move release, perf, soak, coverage, over-600s, extra browser and second-toolchain steps to when = "nightly", drop docs/ globs from a test gate's paths, scope browser paths to UI/server/web/assets, install npm once in a step cached on the lockfile hash, and move pipeline tests/lints into .gatekeeper/gates/ (.drover/pipelines/ is for release, promotion, deploy and ops only); a gate or pipeline that must keep one goes in [core.pr_speed] allow with its gate, rule and why. Rerun: `./.gatekeeper/run check --gate core/pr-speed`

## max-budget-allowed

Writes `.gatekeeper/config.toml`:

```
packs = ["core"]
integration = "main"
pin = "checkout"

[core.pr_speed]
allow = [{ gate = "slow", rule = "max-budget", why = "monolithic migration check pending sharding" }]
```

Writes `.gatekeeper/gates/slow.toml`:

```
about = "slow gate"
fix = "none"
budget_secs = 900
run = "sh scripts/migrate.sh"
```

The gate passes.

## max-budget-at-cap

Writes `.gatekeeper/gates/unit.toml`:

```
about = "unit gate"
fix = "none"
budget_secs = 600
run = "cargo nextest run --workspace"
```

The gate passes.

## max-budget-nightly

Writes `.gatekeeper/gates/soak.toml`:

```
about = "soak gate"
fix = "none"
budget_secs = 1800
when = "nightly"
run = "cargo nextest run --workspace"
```

The gate passes.

## max-budget-on-pr

Writes `.gatekeeper/gates/slow.toml`:

```
about = "slow gate"
fix = "none"
budget_secs = 900
run = "cargo nextest run --workspace"
```

The gate fails and its log prints `.gatekeeper/gates/slow.toml: budget_secs is 900s, over the 600s PR-head cap`.

Fix: move release, perf, soak, coverage, over-600s, extra browser and second-toolchain steps to when = "nightly", drop docs/ globs from a test gate's paths, scope browser paths to UI/server/web/assets, install npm once in a step cached on the lockfile hash, and move pipeline tests/lints into .gatekeeper/gates/ (.drover/pipelines/ is for release, promotion, deploy and ops only); a gate or pipeline that must keep one goes in [core.pr_speed] allow with its gate, rule and why. Rerun: `./.gatekeeper/run check --gate core/pr-speed`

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

Fix: move release, perf, soak, coverage, over-600s, extra browser and second-toolchain steps to when = "nightly", drop docs/ globs from a test gate's paths, scope browser paths to UI/server/web/assets, install npm once in a step cached on the lockfile hash, and move pipeline tests/lints into .gatekeeper/gates/ (.drover/pipelines/ is for release, promotion, deploy and ops only); a gate or pipeline that must keep one goes in [core.pr_speed] allow with its gate, rule and why. Rerun: `./.gatekeeper/run check --gate core/pr-speed`

## pipeline-tests-allowed

Writes `.drover/pipelines/smoke.toml`:

```
on = ["merge"]
branch = ["staging"]

[[step]]
name = "smoke"
run = "npx playwright test"
```

Writes `.gatekeeper/config.toml`:

```
packs = ["core"]
integration = "main"
pin = "checkout"

[core.pr_speed]
allow = [{ gate = "smoke", rule = "pipeline-tests", why = "post-deploy smoke runs against the live staging URL" }]
```

The gate passes.

## pipeline-tests-on-head

Writes `.drover/pipelines/ci.toml`:

```
on = ["head"]

[[step]]
name = "test"
run = "cargo test --workspace --locked"
```

The gate fails and its log prints `.drover/pipelines/ci.toml: pipeline runs `cargo test` on head/merge`.

Fix: move release, perf, soak, coverage, over-600s, extra browser and second-toolchain steps to when = "nightly", drop docs/ globs from a test gate's paths, scope browser paths to UI/server/web/assets, install npm once in a step cached on the lockfile hash, and move pipeline tests/lints into .gatekeeper/gates/ (.drover/pipelines/ is for release, promotion, deploy and ops only); a gate or pipeline that must keep one goes in [core.pr_speed] allow with its gate, rule and why. Rerun: `./.gatekeeper/run check --gate core/pr-speed`

## pipeline-tests-on-merge

Writes `.drover/pipelines/api.toml`:

```
on = ["merge"]
branch = ["staging"]

[[step]]
name = "lint"
run = "cargo clippy --workspace --locked -- -D warnings"
```

The gate fails and its log prints `.drover/pipelines/api.toml: pipeline runs `cargo clippy` on head/merge`.

Fix: move release, perf, soak, coverage, over-600s, extra browser and second-toolchain steps to when = "nightly", drop docs/ globs from a test gate's paths, scope browser paths to UI/server/web/assets, install npm once in a step cached on the lockfile hash, and move pipeline tests/lints into .gatekeeper/gates/ (.drover/pipelines/ is for release, promotion, deploy and ops only); a gate or pipeline that must keep one goes in [core.pr_speed] allow with its gate, rule and why. Rerun: `./.gatekeeper/run check --gate core/pr-speed`

## pipeline-tests-release-only

Writes `.drover/pipelines/release.toml`:

```
on = ["merge"]
branch = ["main"]

[[step]]
name = "build"
run = "cargo build --release --locked"
```

The gate passes.

## pipeline-tests-schedule

Writes `.drover/pipelines/soak.toml`:

```
on = ["schedule"]

[[step]]
name = "soak"
run = "cargo test --release --locked"
```

The gate passes.

## proptest-recipe-on

Writes `.gatekeeper/config.toml`:

```
packs = ["core", "rust"]
integration = "main"
pin = "checkout"

[rust.proptest]
paths = ["crates/**"]
cases = 128
nightly_cases = 20000
```

The gate passes.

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

Fix: move release, perf, soak, coverage, over-600s, extra browser and second-toolchain steps to when = "nightly", drop docs/ globs from a test gate's paths, scope browser paths to UI/server/web/assets, install npm once in a step cached on the lockfile hash, and move pipeline tests/lints into .gatekeeper/gates/ (.drover/pipelines/ is for release, promotion, deploy and ops only); a gate or pipeline that must keep one goes in [core.pr_speed] allow with its gate, rule and why. Rerun: `./.gatekeeper/run check --gate core/pr-speed`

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

Fix: move release, perf, soak, coverage, over-600s, extra browser and second-toolchain steps to when = "nightly", drop docs/ globs from a test gate's paths, scope browser paths to UI/server/web/assets, install npm once in a step cached on the lockfile hash, and move pipeline tests/lints into .gatekeeper/gates/ (.drover/pipelines/ is for release, promotion, deploy and ops only); a gate or pipeline that must keep one goes in [core.pr_speed] allow with its gate, rule and why. Rerun: `./.gatekeeper/run check --gate core/pr-speed`
