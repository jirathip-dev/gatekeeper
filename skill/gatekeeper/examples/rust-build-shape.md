# rust/build-shape: what a failure looks like

Each case is one change on the pack's fixture repo. `gatekeeper selftest` runs every case and fails unless the gate fails on it printing the line shown, so these examples cannot go stale.

## allow-listed

Writes `.gatekeeper/config.toml`:

```
packs = ["rust"]
integration = "main"
pin = "checkout"

[rust.own_process]
signals = "installs a signal handler for the whole process"
```

Writes `tests/main.rs`:

```
#[test]
fn works() {}
```

Writes `tests/signals.rs`:

```
#[test]
fn works() {}
```

The gate passes.

## autotests-off

Writes `Cargo.toml` (not shown).

Writes `tests/main.rs`:

```
#[test]
fn works() {}
```

Writes `tests/old.rs`:

```
#[test]
fn works() {}
```

The gate passes.

## ceiling-held

Writes `ci/ratchet/build-shape-fixture.d/2026-11-30-3.toml`:

```
ceiling = 3
```

Writes `tests/a.rs`:

```
#[test]
fn works() {}
```

Writes `tests/b.rs`:

```
#[test]
fn works() {}
```

Writes `tests/c.rs`:

```
#[test]
fn works() {}
```

The gate passes.

## deps-debug-unset

Writes `Cargo.toml` (not shown).

The gate fails and its log prints `Cargo.toml: [profile.dev.package."*"] debug = unset: dev and test builds keep line tables only and no dependency debug info; set debug = false`.

Fix: fold the crate's tests into one tests/main.rs with a mod per area and a shared tests/support module; a target that needs its own process (harness = false, global env or signal state) goes under [rust.own_process] with its reason; once the count falls, lower the ceiling: ./.gatekeeper/run baseline rust/build-shape; drop lto from [profile.dev] and [profile.test]; set debug = "line-tables-only" in [profile.dev] and debug = false in [profile.dev.package."*"] and drop debug from [profile.test]; a repo that needs full dev debug info (firmware debugged over JTAG) sets [rust] full_dev_debug = "<reason>" instead. Rerun: `./.gatekeeper/run check --gate rust/build-shape`

## dev-debug-full

Writes `Cargo.toml` (not shown).

The gate fails and its log prints `Cargo.toml: [profile.dev] debug = "full": dev and test builds keep line tables only and no dependency debug info; set debug = "line-tables-only"`.

Fix: fold the crate's tests into one tests/main.rs with a mod per area and a shared tests/support module; a target that needs its own process (harness = false, global env or signal state) goes under [rust.own_process] with its reason; once the count falls, lower the ceiling: ./.gatekeeper/run baseline rust/build-shape; drop lto from [profile.dev] and [profile.test]; set debug = "line-tables-only" in [profile.dev] and debug = false in [profile.dev.package."*"] and drop debug from [profile.test]; a repo that needs full dev debug info (firmware debugged over JTAG) sets [rust] full_dev_debug = "<reason>" instead. Rerun: `./.gatekeeper/run check --gate rust/build-shape`

## dev-debug-unset

Writes `Cargo.toml` (not shown).

The gate fails and its log prints `Cargo.toml: [profile.dev] debug = unset: dev and test builds keep line tables only and no dependency debug info; set debug = "line-tables-only"`.

Fix: fold the crate's tests into one tests/main.rs with a mod per area and a shared tests/support module; a target that needs its own process (harness = false, global env or signal state) goes under [rust.own_process] with its reason; once the count falls, lower the ceiling: ./.gatekeeper/run baseline rust/build-shape; drop lto from [profile.dev] and [profile.test]; set debug = "line-tables-only" in [profile.dev] and debug = false in [profile.dev.package."*"] and drop debug from [profile.test]; a repo that needs full dev debug info (firmware debugged over JTAG) sets [rust] full_dev_debug = "<reason>" instead. Rerun: `./.gatekeeper/run check --gate rust/build-shape`

## dir-main-counts

Writes `tests/a.rs`:

```
#[test]
fn works() {}
```

Writes `tests/b/main.rs`:

```
#[test]
fn works() {}
```

The gate fails and its log prints `build-shape-fixture: 2 integration-test binaries, over 1`.

Fix: fold the crate's tests into one tests/main.rs with a mod per area and a shared tests/support module; a target that needs its own process (harness = false, global env or signal state) goes under [rust.own_process] with its reason; once the count falls, lower the ceiling: ./.gatekeeper/run baseline rust/build-shape; drop lto from [profile.dev] and [profile.test]; set debug = "line-tables-only" in [profile.dev] and debug = false in [profile.dev.package."*"] and drop debug from [profile.test]; a repo that needs full dev debug info (firmware debugged over JTAG) sets [rust] full_dev_debug = "<reason>" instead. Rerun: `./.gatekeeper/run check --gate rust/build-shape`

## extra-keys

Writes `Cargo.toml` (not shown).

The gate passes.

## fell-and-not-lowered

Writes `ci/ratchet/build-shape-fixture.d/2026-11-30-3.toml`:

```
ceiling = 3
```

Writes `tests/a.rs`:

```
#[test]
fn works() {}
```

Writes `tests/b.rs`:

```
#[test]
fn works() {}
```

The gate fails and its log prints `build-shape-fixture: 2 integration-test binaries, a step under the ceiling 3: ./.gatekeeper/run baseline rust/build-shape`.

Fix: fold the crate's tests into one tests/main.rs with a mod per area and a shared tests/support module; a target that needs its own process (harness = false, global env or signal state) goes under [rust.own_process] with its reason; once the count falls, lower the ceiling: ./.gatekeeper/run baseline rust/build-shape; drop lto from [profile.dev] and [profile.test]; set debug = "line-tables-only" in [profile.dev] and debug = false in [profile.dev.package."*"] and drop debug from [profile.test]; a repo that needs full dev debug info (firmware debugged over JTAG) sets [rust] full_dev_debug = "<reason>" instead. Rerun: `./.gatekeeper/run check --gate rust/build-shape`

## full-dev-debug

Writes `.gatekeeper/config.toml`:

```
packs = ["rust"]
integration = "main"
pin = "checkout"

[rust]
full_dev_debug = "firmware: GDB over JTAG needs full debug info"
```

Writes `Cargo.toml` (not shown).

The gate passes.

## lto-in-dev

Writes `Cargo.toml` (not shown).

The gate fails and its log prints `Cargo.toml: [profile.dev] lto = "thin": dev and test builds link without LTO; drop the key`.

Fix: fold the crate's tests into one tests/main.rs with a mod per area and a shared tests/support module; a target that needs its own process (harness = false, global env or signal state) goes under [rust.own_process] with its reason; once the count falls, lower the ceiling: ./.gatekeeper/run baseline rust/build-shape; drop lto from [profile.dev] and [profile.test]; set debug = "line-tables-only" in [profile.dev] and debug = false in [profile.dev.package."*"] and drop debug from [profile.test]; a repo that needs full dev debug info (firmware debugged over JTAG) sets [rust] full_dev_debug = "<reason>" instead. Rerun: `./.gatekeeper/run check --gate rust/build-shape`

## lto-in-release

Writes `Cargo.toml` (not shown).

The gate passes.

## lto-in-test

Writes `Cargo.toml` (not shown).

The gate fails and its log prints `Cargo.toml: [profile.test] lto = true: dev and test builds link without LTO; drop the key`.

Fix: fold the crate's tests into one tests/main.rs with a mod per area and a shared tests/support module; a target that needs its own process (harness = false, global env or signal state) goes under [rust.own_process] with its reason; once the count falls, lower the ceiling: ./.gatekeeper/run baseline rust/build-shape; drop lto from [profile.dev] and [profile.test]; set debug = "line-tables-only" in [profile.dev] and debug = false in [profile.dev.package."*"] and drop debug from [profile.test]; a repo that needs full dev debug info (firmware debugged over JTAG) sets [rust] full_dev_debug = "<reason>" instead. Rerun: `./.gatekeeper/run check --gate rust/build-shape`

## one-main-with-modules

Writes `tests/area/mod.rs`:

```
#[test]
fn works() {}
```

Writes `tests/main.rs`:

```
mod area;
mod support;
```

Writes `tests/support/mod.rs`:

```
pub fn helper() {}
```

The gate passes.

## over-the-ceiling

Writes `ci/ratchet/build-shape-fixture.d/2026-11-30-2.toml`:

```
ceiling = 2
```

Writes `tests/a.rs`:

```
#[test]
fn works() {}
```

Writes `tests/b.rs`:

```
#[test]
fn works() {}
```

Writes `tests/c.rs`:

```
#[test]
fn works() {}
```

The gate fails and its log prints `build-shape-fixture: 3 integration-test binaries, over the ceiling 2`.

Fix: fold the crate's tests into one tests/main.rs with a mod per area and a shared tests/support module; a target that needs its own process (harness = false, global env or signal state) goes under [rust.own_process] with its reason; once the count falls, lower the ceiling: ./.gatekeeper/run baseline rust/build-shape; drop lto from [profile.dev] and [profile.test]; set debug = "line-tables-only" in [profile.dev] and debug = false in [profile.dev.package."*"] and drop debug from [profile.test]; a repo that needs full dev debug info (firmware debugged over JTAG) sets [rust] full_dev_debug = "<reason>" instead. Rerun: `./.gatekeeper/run check --gate rust/build-shape`

## test-debug-on

Writes `Cargo.toml` (not shown).

The gate fails and its log prints `Cargo.toml: [profile.test] debug = true: dev and test builds keep line tables only and no dependency debug info; drop the key`.

Fix: fold the crate's tests into one tests/main.rs with a mod per area and a shared tests/support module; a target that needs its own process (harness = false, global env or signal state) goes under [rust.own_process] with its reason; once the count falls, lower the ceiling: ./.gatekeeper/run baseline rust/build-shape; drop lto from [profile.dev] and [profile.test]; set debug = "line-tables-only" in [profile.dev] and debug = false in [profile.dev.package."*"] and drop debug from [profile.test]; a repo that needs full dev debug info (firmware debugged over JTAG) sets [rust] full_dev_debug = "<reason>" instead. Rerun: `./.gatekeeper/run check --gate rust/build-shape`

## test-table

Writes `Cargo.toml` (not shown).

Writes `checks/smoke.rs`:

```
#[test]
fn works() {}
```

Writes `tests/main.rs`:

```
#[test]
fn works() {}
```

The gate fails and its log prints `build-shape-fixture: 2 integration-test binaries, over 1`.

Fix: fold the crate's tests into one tests/main.rs with a mod per area and a shared tests/support module; a target that needs its own process (harness = false, global env or signal state) goes under [rust.own_process] with its reason; once the count falls, lower the ceiling: ./.gatekeeper/run baseline rust/build-shape; drop lto from [profile.dev] and [profile.test]; set debug = "line-tables-only" in [profile.dev] and debug = false in [profile.dev.package."*"] and drop debug from [profile.test]; a repo that needs full dev debug info (firmware debugged over JTAG) sets [rust] full_dev_debug = "<reason>" instead. Rerun: `./.gatekeeper/run check --gate rust/build-shape`

## two-files

Writes `tests/a.rs`:

```
#[test]
fn works() {}
```

Writes `tests/b.rs`:

```
#[test]
fn works() {}
```

The gate fails and its log prints `build-shape-fixture: 2 integration-test binaries, over 1`.

Fix: fold the crate's tests into one tests/main.rs with a mod per area and a shared tests/support module; a target that needs its own process (harness = false, global env or signal state) goes under [rust.own_process] with its reason; once the count falls, lower the ceiling: ./.gatekeeper/run baseline rust/build-shape; drop lto from [profile.dev] and [profile.test]; set debug = "line-tables-only" in [profile.dev] and debug = false in [profile.dev.package."*"] and drop debug from [profile.test]; a repo that needs full dev debug info (firmware debugged over JTAG) sets [rust] full_dev_debug = "<reason>" instead. Rerun: `./.gatekeeper/run check --gate rust/build-shape`
