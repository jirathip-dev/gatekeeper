# rust/test-runner: what a failure looks like

Each case is one change on the pack's fixture repo. `gatekeeper selftest` runs every case and fails unless the gate fails on it printing the line shown, so these examples cannot go stale.

## baseline-fixed-is-stale

Writes `.gatekeeper/baseline/rust-test-runner.txt`:

```
.gatekeeper/gates/test.toml: runs cargo test without --doc: run the tests with cargo nextest run and the doctests with cargo test --doc
```

The gate fails and its log prints `stale: shrink the baseline (./.gatekeeper/run baseline rust/test-runner)`.

Fix: run the tests with {tool:cargo-nextest} nextest run (the pack's rust/test) and the doctests with cargo test --doc --workspace (the pack's rust/doctest), or drop the repo's own gate of that name; a repo that cannot move yet lists today's findings: ./.gatekeeper/run baseline rust/test-runner, and drops each once fixed. Rerun: `./.gatekeeper/run check --gate rust/test-runner`

## baseline-held

Writes `.gatekeeper/baseline/rust-test-runner.txt`:

```
.gatekeeper/gates/test.toml: runs cargo test without --doc: run the tests with cargo nextest run and the doctests with cargo test --doc
```

Writes `.gatekeeper/gates/test.toml`:

```
about = "the repo's own test"
fix = "none"
budget_secs = 60
run = "cargo test --workspace --locked"
```

The gate passes.

## baseline-new-violation

Writes `.gatekeeper/baseline/rust-test-runner.txt`:

```
.gatekeeper/gates/test.toml: runs cargo test without --doc: run the tests with cargo nextest run and the doctests with cargo test --doc
```

Writes `.gatekeeper/gates/doctest.toml`:

```
about = "the repo's own doctest"
fix = "none"
budget_secs = 60
run = "true"
```

Writes `.gatekeeper/gates/test.toml`:

```
about = "the repo's own test"
fix = "none"
budget_secs = 60
run = "cargo test --workspace --locked"
```

Writes `src/lib.rs`:

```
/// Adds two numbers, or `None` on overflow.
///
/// ```
/// assert_eq!(fixture::add(1, 2), Some(3));
/// ```
#[must_use]
pub fn add(a: u32, b: u32) -> Option<u32> {
    a.checked_add(b)
}
```

The gate fails and its log prints `crate fixture: its doc comments hold a Rust code block`.

Fix: run the tests with {tool:cargo-nextest} nextest run (the pack's rust/test) and the doctests with cargo test --doc --workspace (the pack's rust/doctest), or drop the repo's own gate of that name; a repo that cannot move yet lists today's findings: ./.gatekeeper/run baseline rust/test-runner, and drops each once fixed. Rerun: `./.gatekeeper/run check --gate rust/test-runner`

## doctest-false

Writes `.gatekeeper/gates/doctest.toml`:

```
about = "the repo's own doctest"
fix = "none"
budget_secs = 60
run = "true"
```

Writes `Cargo.toml` (not shown).

Writes `src/lib.rs`:

```
/// Adds two numbers, or `None` on overflow.
///
/// ```
/// assert_eq!(fixture::add(1, 2), Some(3));
/// ```
#[must_use]
pub fn add(a: u32, b: u32) -> Option<u32> {
    a.checked_add(b)
}
```

The gate passes.

## no-doc-gate

Writes `.gatekeeper/gates/doctest.toml`:

```
about = "the repo's own doctest"
fix = "none"
budget_secs = 60
run = "true"
```

Writes `src/lib.rs`:

```
/// Adds two numbers, or `None` on overflow.
///
/// ```
/// assert_eq!(fixture::add(1, 2), Some(3));
/// ```
#[must_use]
pub fn add(a: u32, b: u32) -> Option<u32> {
    a.checked_add(b)
}
```

The gate fails and its log prints `crate fixture: its doc comments hold a Rust code block and no gate runs cargo test --doc`.

Fix: run the tests with {tool:cargo-nextest} nextest run (the pack's rust/test) and the doctests with cargo test --doc --workspace (the pack's rust/doctest), or drop the repo's own gate of that name; a repo that cannot move yet lists today's findings: ./.gatekeeper/run baseline rust/test-runner, and drops each once fixed. Rerun: `./.gatekeeper/run check --gate rust/test-runner`

## no-fenced-rust-block

Writes `.gatekeeper/gates/doctest.toml`:

```
about = "the repo's own doctest"
fix = "none"
budget_secs = 60
run = "true"
```

Writes `src/lib.rs`:

```
//! The fixture.
//!
//! ```text
//! add(1, 2) = 3
//! ```

/// Adds two numbers.
///
/// ```ignore
/// assert_eq!(fixture::add(1, 2), Some(3));
/// ```
#[must_use]
pub fn add(a: u32, b: u32) -> Option<u32> {
    a.checked_add(b)
}
```

The gate passes.

## no-nextest

Writes `.gatekeeper/gates/test.toml`:

```
about = "the repo's own test"
fix = "none"
budget_secs = 60
run = "sh scripts/test.sh"
```

Writes `tests/main.rs`:

```
#[test]
fn adds() {
    assert_eq!(fixture::add(1, 2), Some(3));
}
```

The gate fails and its log prints `the workspace has tests and no gate runs cargo nextest run`.

Fix: run the tests with {tool:cargo-nextest} nextest run (the pack's rust/test) and the doctests with cargo test --doc --workspace (the pack's rust/doctest), or drop the repo's own gate of that name; a repo that cannot move yet lists today's findings: ./.gatekeeper/run baseline rust/test-runner, and drops each once fixed. Rerun: `./.gatekeeper/run check --gate rust/test-runner`

## own-gates-on-nextest

Writes `.gatekeeper/gates/doctest.toml`:

```
about = "the repo's own doctest"
fix = "none"
budget_secs = 60
run = "cargo test --doc --workspace"
```

Writes `.gatekeeper/gates/test.toml`:

```
about = "the repo's own test"
fix = "none"
budget_secs = 60
run = "cargo nextest run --workspace"
```

Writes `src/lib.rs`:

```
/// Adds two numbers, or `None` on overflow.
///
/// ```
/// assert_eq!(fixture::add(1, 2), Some(3));
/// ```
#[must_use]
pub fn add(a: u32, b: u32) -> Option<u32> {
    a.checked_add(b)
}
```

Writes `tests/main.rs`:

```
#[test]
fn adds() {
    assert_eq!(fixture::add(1, 2), Some(3));
}
```

The gate passes.

## plain-cargo-test

Writes `.gatekeeper/gates/test.toml`:

```
about = "the repo's own test"
fix = "none"
budget_secs = 60
run = "cargo test --workspace --locked"
```

The gate fails and its log prints `.gatekeeper/gates/test.toml: runs cargo test without --doc`.

Fix: run the tests with {tool:cargo-nextest} nextest run (the pack's rust/test) and the doctests with cargo test --doc --workspace (the pack's rust/doctest), or drop the repo's own gate of that name; a repo that cannot move yet lists today's findings: ./.gatekeeper/run baseline rust/test-runner, and drops each once fixed. Rerun: `./.gatekeeper/run check --gate rust/test-runner`
