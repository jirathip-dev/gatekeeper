# core/test-health: what a failure looks like

Each case is one change on the pack's fixture repo. `gatekeeper selftest` runs every case and fails unless the gate fails on it printing the line shown, so these examples cannot go stale.

## a-step-under

Writes `crates/low/src/more.rs`:

```
pub fn more() -> u32 {
    2
}

pub fn most() -> u32 {
    3
}
```

The gate fails and its log prints `ratio 0.93 is a step under the ceiling 1.20: lower it`.

Fix: delete tests or test code; a ratio a whole step under its ceiling turns the ratchet: ./.gatekeeper/run baseline core/test-health adds a lower file. A ceiling file is never edited or deleted; a raise is the owner's decision: a new file with `ceiling = <new>` and `raise = <n>` (1 for the first raise, then 2), and a commit that carries `Ratchet: test-health <old> → <new> (#issue, q<N>)`. Rerun: `./.gatekeeper/run check --gate core/test-health`

## after-a-raise

On the base, writes `ci/tests/ratio.d/2026-11-26-130.toml`:

```
ceiling = 1.30
raise = 1
```

Writes `crates/low/tests/more.rs`:

```
#[test]
fn seven() {}
```

The gate passes and its log prints `ceiling 1.30`.

## after-a-raise-over

On the base, writes `ci/tests/ratio.d/2026-11-26-130.toml`:

```
ceiling = 1.30
raise = 1
```

Writes `crates/low/tests/more.rs`:

```
#[test]
fn seven() {}

#[test]
fn eight() {}

#[test]
fn nine() {}
```

The gate fails and its log prints `over the ceiling 1.30 (ci/tests/ratio.d/2026-11-26-130.toml)`.

Fix: delete tests or test code; a ratio a whole step under its ceiling turns the ratchet: ./.gatekeeper/run baseline core/test-health adds a lower file. A ceiling file is never edited or deleted; a raise is the owner's decision: a new file with `ceiling = <new>` and `raise = <n>` (1 for the first raise, then 2), and a commit that carries `Ratchet: test-health <old> → <new> (#issue, q<N>)`. Rerun: `./.gatekeeper/run check --gate core/test-health`

## behind-a-lower-ceiling

After the branch left it, the base writes `ci/tests/ratio.d/2026-11-26-115.toml`:

```
ceiling = 1.15
```

Writes `docs/b.md`:

```
words
```

The gate passes.

## behind-the-same-quarantine

After the branch left it, the base writes `ci/tests/flaky.d/demo-app-tests-adds.toml`:

```
test = "demo-app tests::adds"
since = "2026-11-26"
sha = "b2e8033"
issue = 8
```

Writes `ci/tests/flaky.d/adds.toml`:

```
test = "demo-app tests::adds"
since = "2026-11-26"
sha = "b2e8033"
issue = 8
```

The gate passes.

## ceiling-edited

Writes `ci/tests/ratio.d/2026-11-25-120.toml`:

```
ceiling = 1.2
```

The gate fails and its log prints `ci/tests/ratio.d/2026-11-25-120.toml: a ceiling file is never edited or deleted`.

Fix: delete tests or test code; a ratio a whole step under its ceiling turns the ratchet: ./.gatekeeper/run baseline core/test-health adds a lower file. A ceiling file is never edited or deleted; a raise is the owner's decision: a new file with `ceiling = <new>` and `raise = <n>` (1 for the first raise, then 2), and a commit that carries `Ratchet: test-health <old> → <new> (#issue, q<N>)`. Rerun: `./.gatekeeper/run check --gate core/test-health`

## ceiling-raised-by-a-new-file

Writes `ci/tests/ratio.d/2026-11-26-125.toml`:

```
ceiling = 1.25
```

The gate fails and its log prints `ci/tests/ratio.d/2026-11-26-125.toml: ceiling 1.25 is not under the base's ceiling 1.20`.

Fix: delete tests or test code; a ratio a whole step under its ceiling turns the ratchet: ./.gatekeeper/run baseline core/test-health adds a lower file. A ceiling file is never edited or deleted; a raise is the owner's decision: a new file with `ceiling = <new>` and `raise = <n>` (1 for the first raise, then 2), and a commit that carries `Ratchet: test-health <old> → <new> (#issue, q<N>)`. Rerun: `./.gatekeeper/run check --gate core/test-health`

## entry-without-issue

Writes `ci/tests/flaky.d/demo-app-tests-adds.toml`:

```
test = "demo-app tests::adds"
since = "2026-11-26"
sha = "b2e8033"
```

The gate fails and its log prints `demo-app tests::adds has no issue`.

Fix: delete tests or test code; a ratio a whole step under its ceiling turns the ratchet: ./.gatekeeper/run baseline core/test-health adds a lower file. A ceiling file is never edited or deleted; a raise is the owner's decision: a new file with `ceiling = <new>` and `raise = <n>` (1 for the first raise, then 2), and a commit that carries `Ratchet: test-health <old> → <new> (#issue, q<N>)`. Rerun: `./.gatekeeper/run check --gate core/test-health`

## in-quarantine

Writes `ci/tests/flaky.d/demo-app-tests-adds.toml`:

```
test = "demo-app tests::adds"
since = "2026-11-20"
sha = "b2e8033"
issue = 42
```

The gate passes.

## inline-tail-counts-as-test

Writes `crates/high/src/extra.rs`:

```
pub fn extra() {}
#[cfg(test)]
mod tests {
    #[test]
    fn extra() {}
}
```

The gate fails and its log prints `ratio 1.37 is over the ceiling 1.20`.

Fix: delete tests or test code; a ratio a whole step under its ceiling turns the ratchet: ./.gatekeeper/run baseline core/test-health adds a lower file. A ceiling file is never edited or deleted; a raise is the owner's decision: a new file with `ceiling = <new>` and `raise = <n>` (1 for the first raise, then 2), and a commit that carries `Ratchet: test-health <old> → <new> (#issue, q<N>)`. Rerun: `./.gatekeeper/run check --gate core/test-health`

## no-ceiling

Removes `ci/tests/ratio.d/2026-11-25-120.toml`.

The gate fails and its log prints `no ceiling in ci/tests/ratio.d`.

Fix: delete tests or test code; a ratio a whole step under its ceiling turns the ratchet: ./.gatekeeper/run baseline core/test-health adds a lower file. A ceiling file is never edited or deleted; a raise is the owner's decision: a new file with `ceiling = <new>` and `raise = <n>` (1 for the first raise, then 2), and a commit that carries `Ratchet: test-health <old> → <new> (#issue, q<N>)`. Rerun: `./.gatekeeper/run check --gate core/test-health`

## over-ceiling

Writes `crates/low/tests/more.rs`:

```
#[test]
fn seven() {}
```

The gate fails and its log prints `ratio 1.29 is over the ceiling 1.20 (ci/tests/ratio.d/2026-11-25-120.toml)`.

Fix: delete tests or test code; a ratio a whole step under its ceiling turns the ratchet: ./.gatekeeper/run baseline core/test-health adds a lower file. A ceiling file is never edited or deleted; a raise is the owner's decision: a new file with `ceiling = <new>` and `raise = <n>` (1 for the first raise, then 2), and a commit that carries `Ratchet: test-health <old> → <new> (#issue, q<N>)`. Rerun: `./.gatekeeper/run check --gate core/test-health`

## quarantine-ended

Writes `ci/tests/flaky.d/demo-app-tests-adds.toml`:

```
test = "demo-app tests::adds"
since = "2026-11-19"
sha = "b2e8033"
issue = 42
```

The gate fails and its log prints `quarantine ended 2026-11-26 (#42): fix or delete demo-app tests::adds`.

Fix: delete tests or test code; a ratio a whole step under its ceiling turns the ratchet: ./.gatekeeper/run baseline core/test-health adds a lower file. A ceiling file is never edited or deleted; a raise is the owner's decision: a new file with `ceiling = <new>` and `raise = <n>` (1 for the first raise, then 2), and a commit that carries `Ratchet: test-health <old> → <new> (#issue, q<N>)`. Rerun: `./.gatekeeper/run check --gate core/test-health`

## quarantine-renewed

Writes `ci/tests/flaky.d/demo-app-tests-reconnects-again.toml`:

```
test = "demo-app tests::reconnects"
since = "2026-11-26"
sha = "b2e8033"
issue = 8
```

Removes `ci/tests/flaky.d/demo-app-tests-reconnects.toml`.

The gate fails and its log prints `demo-app tests::reconnects replaces its deleted entry: a quarantine is never renewed`.

Fix: delete tests or test code; a ratio a whole step under its ceiling turns the ratchet: ./.gatekeeper/run baseline core/test-health adds a lower file. A ceiling file is never edited or deleted; a raise is the owner's decision: a new file with `ceiling = <new>` and `raise = <n>` (1 for the first raise, then 2), and a commit that carries `Ratchet: test-health <old> → <new> (#issue, q<N>)`. Rerun: `./.gatekeeper/run check --gate core/test-health`

## raised-with-another-number

Writes `ci/tests/ratio.d/2026-11-26-130.toml`:

```
ceiling = 1.30
raise = 1
```

Writes `crates/low/tests/more.rs`:

```
#[test]
fn seven() {}
```

Commits with the message:

```
test-health: the owner raised the ceiling

Ratchet: test-health 1.20 → 1.25 (#5, q7)
```

The gate fails and its log prints `ci/tests/ratio.d/2026-11-26-130.toml: a raise is the owner's decision: no commit carries `Ratchet: test-health 1.20 → 1.30 (#issue, q<N>)``.

Fix: delete tests or test code; a ratio a whole step under its ceiling turns the ratchet: ./.gatekeeper/run baseline core/test-health adds a lower file. A ceiling file is never edited or deleted; a raise is the owner's decision: a new file with `ceiling = <new>` and `raise = <n>` (1 for the first raise, then 2), and a commit that carries `Ratchet: test-health <old> → <new> (#issue, q<N>)`. Rerun: `./.gatekeeper/run check --gate core/test-health`

## raised-with-trailer

Writes `ci/tests/ratio.d/2026-11-26-130.toml`:

```
ceiling = 1.30
raise = 1
```

Writes `crates/low/tests/more.rs`:

```
#[test]
fn seven() {}
```

Commits with the message:

```
test-health: the owner raised the ceiling

Ratchet: test-health 1.20 → 1.30 (#5, q7)
```

The gate passes and its log prints `ceiling 1.30`.

## raised-without-trailer

Writes `ci/tests/ratio.d/2026-11-26-130.toml`:

```
ceiling = 1.30
raise = 1
```

Writes `crates/low/tests/more.rs`:

```
#[test]
fn seven() {}
```

The gate fails and its log prints `ci/tests/ratio.d/2026-11-26-130.toml: a raise is the owner's decision: no commit carries `Ratchet: test-health 1.20 → 1.30 (#issue, q<N>)``.

Fix: delete tests or test code; a ratio a whole step under its ceiling turns the ratchet: ./.gatekeeper/run baseline core/test-health adds a lower file. A ceiling file is never edited or deleted; a raise is the owner's decision: a new file with `ceiling = <new>` and `raise = <n>` (1 for the first raise, then 2), and a commit that carries `Ratchet: test-health <old> → <new> (#issue, q<N>)`. Rerun: `./.gatekeeper/run check --gate core/test-health`

## src-names-a-shader

Writes `.gatekeeper/config.toml`:

```
packs = ["core"]
integration = "main"
pin = "checkout"

[tests]
src = ["crates/*/src/**/*.wgsl"]
```

Writes `crates/low/src/fill.wgsl`:

```
@fragment
fn fill() -> @location(0) vec4f {
    let red = 1.0;
    let blue = 0.5;
    return vec4f(red, 0.0, blue, 1.0);
}
```

The gate fails and its log prints `ratio 0.93 is a step under the ceiling 1.20: lower it`.

Fix: delete tests or test code; a ratio a whole step under its ceiling turns the ratchet: ./.gatekeeper/run baseline core/test-health adds a lower file. A ceiling file is never edited or deleted; a raise is the owner's decision: a new file with `ceiling = <new>` and `raise = <n>` (1 for the first raise, then 2), and a commit that carries `Ratchet: test-health <old> → <new> (#issue, q<N>)`. Rerun: `./.gatekeeper/run check --gate core/test-health`

## src-override

Writes `.gatekeeper/config.toml`:

```
packs = ["core"]
integration = "main"
pin = "checkout"

[tests]
src = ["crates/low/tests/**"]
```

The gate fails and its log prints `ratio 0.00 is a step under the ceiling 1.20: lower it`.

Fix: delete tests or test code; a ratio a whole step under its ceiling turns the ratchet: ./.gatekeeper/run baseline core/test-health adds a lower file. A ceiling file is never edited or deleted; a raise is the owner's decision: a new file with `ceiling = <new>` and `raise = <n>` (1 for the first raise, then 2), and a commit that carries `Ratchet: test-health <old> → <new> (#issue, q<N>)`. Rerun: `./.gatekeeper/run check --gate core/test-health`

## swift-tests-folder

Writes `Tests/AppTests/a.swift`:

```
func testOne() {}
func testTwo() {}
func testThree() {}
```

The gate fails and its log prints `ratio 1.34 is over the ceiling 1.20`.

Fix: delete tests or test code; a ratio a whole step under its ceiling turns the ratchet: ./.gatekeeper/run baseline core/test-health adds a lower file. A ceiling file is never edited or deleted; a raise is the owner's decision: a new file with `ceiling = <new>` and `raise = <n>` (1 for the first raise, then 2), and a commit that carries `Ratchet: test-health <old> → <new> (#issue, q<N>)`. Rerun: `./.gatekeeper/run check --gate core/test-health`

## ts-spec-files

Writes `web/a.spec.ts`:

```
test("one", () => {});
test("two", () => {});
test("three", () => {});
```

The gate fails and its log prints `ratio 1.34 is over the ceiling 1.20`.

Fix: delete tests or test code; a ratio a whole step under its ceiling turns the ratchet: ./.gatekeeper/run baseline core/test-health adds a lower file. A ceiling file is never edited or deleted; a raise is the owner's decision: a new file with `ceiling = <new>` and `raise = <n>` (1 for the first raise, then 2), and a commit that carries `Ratchet: test-health <old> → <new> (#issue, q<N>)`. Rerun: `./.gatekeeper/run check --gate core/test-health`

## under-one

Writes `ci/tests/ratio.d/2026-11-26-100.toml`:

```
ceiling = 1.00
```

Removes `crates/low/tests/low.rs`.

The gate passes.
