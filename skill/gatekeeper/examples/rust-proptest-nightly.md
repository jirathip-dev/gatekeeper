# rust/proptest-nightly: what a failure looks like

Each case is one change on the pack's fixture repo. `gatekeeper selftest` runs every case and fails unless the gate fails on it printing the line shown, so these examples cannot go stale.

## case-cap

Writes `.gatekeeper/config.toml`:

```
packs = ["rust"]
integration = "main"
pin = "checkout"

[rust.proptest]
paths = ["src/**", "tests/**"]
nightly_cases = 50
```

Writes `Cargo.lock` (not shown).

Writes `Cargo.toml` (not shown).

Writes `tests/props.rs`:

```
use proptest::prelude::*;
use std::sync::atomic::{AtomicU32, Ordering};

static CASES: AtomicU32 = AtomicU32::new(0);

proptest! {
    #[test]
    fn prop_counts_its_cases(_a: u32) {
        let n = CASES.fetch_add(1, Ordering::Relaxed) + 1;
        prop_assert!(n <= 50, "ran more than the 50 cases of the cap");
    }
}
```

The gate passes.

## default-cap

Writes `Cargo.lock` (not shown).

Writes `Cargo.toml` (not shown).

Writes `tests/props.rs`:

```
use proptest::prelude::*;
use std::sync::atomic::{AtomicU32, Ordering};

static CASES: AtomicU32 = AtomicU32::new(0);

proptest! {
    #[test]
    fn prop_counts_its_cases(_a: u32) {
        let n = CASES.fetch_add(1, Ordering::Relaxed) + 1;
        prop_assert!(n <= 9999, "the nightly ran its 10000th case");
    }
}
```

The gate fails and its log prints `the nightly ran its 10000th case`.

Fix: fix the code or the property the log names; a failure found on new cases is saved in a .proptest-regressions file beside its test: commit it, so every run replays it first. Rerun: `./.gatekeeper/run check --gate rust/proptest-nightly`

## failing-regression

Writes `Cargo.lock` (not shown).

Writes `Cargo.toml` (not shown).

Writes `tests/props.proptest-regressions`:

```
# Seeds for failure cases proptest has generated in the past. It is
# automatically read and these particular cases re-run before any
# novel cases are generated.
#
# It is recommended to check this file in to source control so that
# everyone who runs the test benefits from these saved cases.
cc 7c357c1ba6facec189d406b385576c6b6cdb5ca7740493aa03b0c49d6f4329e2 # shrinks to a = 100040755
```

Writes `tests/props.rs`:

```
use proptest::prelude::*;

proptest! {
    #[test]
    fn prop_never_the_saved_value(a: u32) {
        prop_assert_ne!(a, 1_600_652_092);
    }
}
```

The gate fails and its log prints `rust/proptest-nightly: a committed regression failed on replay`.

Fix: fix the code or the property the log names; a failure found on new cases is saved in a .proptest-regressions file beside its test: commit it, so every run replays it first. Rerun: `./.gatekeeper/run check --gate rust/proptest-nightly`
