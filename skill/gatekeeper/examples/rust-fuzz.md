# rust/fuzz: what a failure looks like

Each case is one change on the pack's fixture repo. `gatekeeper selftest` runs every case and fails unless the gate fails on it printing the line shown, so these examples cannot go stale.

## cap-honoured

Writes `.gatekeeper/config.toml`:

```
packs = ["rust"]
integration = "main"
pin = "checkout"

[rust.fuzz]
targets = ["parse"]
cap_secs = 7
```

With the environment:

```
FAKE_CAP=7
```

The gate passes.

## clean-replay

Writes `.gatekeeper/config.toml`:

```
packs = ["rust"]
integration = "main"
pin = "checkout"

[rust.fuzz]
targets = ["parse"]
```

Writes `fuzz/corpus/parse/seed`:

```
hello
```

Writes `fuzz/crashes/parse/fixed-1`:

```
fixed
```

The gate passes.

## missing-cargo-fuzz

Writes `.gatekeeper/config.toml`:

```
packs = ["rust"]
integration = "main"
pin = "checkout"

[rust.fuzz]
targets = ["parse"]
```

With the environment:

```
FAKE_MISSING=cargo-fuzz
```

The gate fails and its log prints `cargo-fuzz is missing: the host's owner installs it with `cargo install cargo-fuzz --locked``.

Fix: a crash input that still crashes, or a new one kept under target/fuzz-crashes/<target>/, names the bug: fix it and commit the minimized input under <dir>/crashes/<target>/ so every night replays it; a crash folder that matches no target never replays: move its inputs to the target's new name, or delete them on purpose with the target; a missing tool is installed on the host by its owner with the command the log names, never by the gate. Rerun: `./.gatekeeper/run check --gate rust/fuzz`

## missing-nightly

Writes `.gatekeeper/config.toml`:

```
packs = ["rust"]
integration = "main"
pin = "checkout"

[rust.fuzz]
targets = ["parse"]
```

With the environment:

```
FAKE_MISSING=nightly
```

The gate fails and its log prints `the nightly toolchain is missing: the host's owner installs it with `rustup toolchain install nightly --profile minimal``.

Fix: a crash input that still crashes, or a new one kept under target/fuzz-crashes/<target>/, names the bug: fix it and commit the minimized input under <dir>/crashes/<target>/ so every night replays it; a crash folder that matches no target never replays: move its inputs to the target's new name, or delete them on purpose with the target; a missing tool is installed on the host by its owner with the command the log names, never by the gate. Rerun: `./.gatekeeper/run check --gate rust/fuzz`

## orphan-discovered

Writes `.gatekeeper/config.toml`:

```
packs = ["rust"]
integration = "main"
pin = "checkout"

[rust.fuzz]
```

Writes `fuzz/crashes/parse/boom`:

```
crash
```

Writes `fuzz/fuzz_targets/parser.rs`:

```
#![no_main]
```

The gate fails and its log prints `fuzz/crashes/parse/: no fuzz target is named parse`.

Fix: a crash input that still crashes, or a new one kept under target/fuzz-crashes/<target>/, names the bug: fix it and commit the minimized input under <dir>/crashes/<target>/ so every night replays it; a crash folder that matches no target never replays: move its inputs to the target's new name, or delete them on purpose with the target; a missing tool is installed on the host by its owner with the command the log names, never by the gate. Rerun: `./.gatekeeper/run check --gate rust/fuzz`

## orphan-empty

Writes `.gatekeeper/config.toml`:

```
packs = ["rust"]
integration = "main"
pin = "checkout"

[rust.fuzz]
```

Writes `fuzz/crashes/parse/.gitkeep`:

```

```

Writes `fuzz/fuzz_targets/parser.rs`:

```
#![no_main]
```

The gate passes.

## orphan-listed

Writes `.gatekeeper/config.toml`:

```
packs = ["rust"]
integration = "main"
pin = "checkout"

[rust.fuzz]
targets = ["parser"]
```

Writes `fuzz/crashes/parse/boom`:

```
crash
```

The gate fails and its log prints `fuzz/crashes/parse/: no fuzz target is named parse`.

Fix: a crash input that still crashes, or a new one kept under target/fuzz-crashes/<target>/, names the bug: fix it and commit the minimized input under <dir>/crashes/<target>/ so every night replays it; a crash folder that matches no target never replays: move its inputs to the target's new name, or delete them on purpose with the target; a missing tool is installed on the host by its owner with the command the log names, never by the gate. Rerun: `./.gatekeeper/run check --gate rust/fuzz`

## red-replay

Writes `.gatekeeper/config.toml`:

```
packs = ["rust"]
integration = "main"
pin = "checkout"

[rust.fuzz]
targets = ["parse"]
```

Writes `fuzz/corpus/parse/seed`:

```
hello
```

Writes `fuzz/crashes/parse/boom`:

```
crash
```

The gate fails and its log prints `fuzz/crashes/parse/boom: still crashes parse`.

Fix: a crash input that still crashes, or a new one kept under target/fuzz-crashes/<target>/, names the bug: fix it and commit the minimized input under <dir>/crashes/<target>/ so every night replays it; a crash folder that matches no target never replays: move its inputs to the target's new name, or delete them on purpose with the target; a missing tool is installed on the host by its owner with the command the log names, never by the gate. Rerun: `./.gatekeeper/run check --gate rust/fuzz`

## rotation-next-day-picks-alpha

Writes `.gatekeeper/config.toml`:

```
packs = ["rust"]
integration = "main"
pin = "checkout"

[rust.fuzz]
```

With the environment:

```
GATEKEEPER_TODAY=2026-12-15
```

Writes `fuzz/corpus/alpha/seed`:

```
hello
```

Writes `fuzz/corpus/beta/seed`:

```
crash
```

Writes `fuzz/fuzz_targets/alpha.rs`:

```
#![no_main]
```

Writes `fuzz/fuzz_targets/beta.rs`:

```
#![no_main]
```

The gate passes.

## rotation-picks-beta

Writes `.gatekeeper/config.toml`:

```
packs = ["rust"]
integration = "main"
pin = "checkout"

[rust.fuzz]
```

With the environment:

```
GATEKEEPER_TODAY=2026-12-14
```

Writes `fuzz/corpus/alpha/seed`:

```
hello
```

Writes `fuzz/corpus/beta/seed`:

```
crash
```

Writes `fuzz/fuzz_targets/alpha.rs`:

```
#![no_main]
```

Writes `fuzz/fuzz_targets/beta.rs`:

```
#![no_main]
```

The gate fails and its log prints `beta: new crash, minimized input kept as target/fuzz-crashes/beta/crash-1`.

Fix: a crash input that still crashes, or a new one kept under target/fuzz-crashes/<target>/, names the bug: fix it and commit the minimized input under <dir>/crashes/<target>/ so every night replays it; a crash folder that matches no target never replays: move its inputs to the target's new name, or delete them on purpose with the target; a missing tool is installed on the host by its owner with the command the log names, never by the gate. Rerun: `./.gatekeeper/run check --gate rust/fuzz`

## tmin-fails

Writes `.gatekeeper/config.toml`:

```
packs = ["rust"]
integration = "main"
pin = "checkout"

[rust.fuzz]
targets = ["parse"]
```

With the environment:

```
FAKE_TMIN=fail
```

Writes `fuzz/corpus/parse/seed`:

```
crash
```

The gate fails and its log prints `parse: new crash, input not minimized by cargo fuzz tmin, kept as target/fuzz-crashes/parse/crash-1`.

Fix: a crash input that still crashes, or a new one kept under target/fuzz-crashes/<target>/, names the bug: fix it and commit the minimized input under <dir>/crashes/<target>/ so every night replays it; a crash folder that matches no target never replays: move its inputs to the target's new name, or delete them on purpose with the target; a missing tool is installed on the host by its owner with the command the log names, never by the gate. Rerun: `./.gatekeeper/run check --gate rust/fuzz`
