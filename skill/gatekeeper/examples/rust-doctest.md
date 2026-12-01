# rust/doctest: what a failure looks like

Each case is one change on the pack's fixture repo. `gatekeeper selftest` runs every case and fails unless the gate fails on it printing the line shown, so these examples cannot go stale.

## failing-doctest

Writes `src/lib.rs`:

```
/// Adds two numbers, or `None` on overflow.
///
/// ```
/// assert_eq!(fixture::add(1, 1), Some(3));
/// ```
#[must_use]
pub fn add(a: u32, b: u32) -> Option<u32> {
    a.checked_add(b)
}
```

The gate fails and its log prints `test result: FAILED`.

Fix: fix the doc example the log names, or fence a block that is no Rust as text. Rerun: `./.gatekeeper/run check --gate rust/doctest`
