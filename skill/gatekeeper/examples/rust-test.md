# rust/test: what a failure looks like

Each case is one change on the pack's fixture repo. `gatekeeper selftest` runs every case and fails unless the gate fails on it printing the line shown, so these examples cannot go stale.

## failing-test

Writes `tests/main.rs`:

```
#[test]
fn adds() {
    assert_eq!(fixture::add(1, 1), Some(3));
}
```

The gate fails and its log prints `FAIL`.

Fix: fix the failing or slow test the log names. Rerun: `./.gatekeeper/run check --gate rust/test`
