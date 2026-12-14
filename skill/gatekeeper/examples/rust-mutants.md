# rust/mutants: what a failure looks like

Each case is one change on the pack's fixture repo. `gatekeeper selftest` runs every case and fails unless the gate fails on it printing the line shown, so these examples cannot go stale.

## cap-reached

Writes `.gatekeeper/baseline/rust-mutants.txt`:

```
src/lib.rs: replace add -> u32 with 0
```

Writes `.gatekeeper/config.toml`:

```
packs = ["rust"]
integration = "main"
pin = "checkout"

[rust.mutants]
paths = ["src/**"]
cap_secs = 2
```

With the environment:

```
FAKE_SLOW=1
```

Writes `fake/caught.txt`:

```
src/lib.rs:3:7: replace + with - in add
```

The gate fails and its log prints `cap reached after 1 mutants in 2 s: narrow [rust.mutants] paths or raise cap_secs`.

Fix: a new survivor names code no test checks: add a test that fails under that mutant; a stale line goes from .gatekeeper/baseline/rust-mutants.txt (delete it, or ./.gatekeeper/run baseline rust/mutants); a missing tool is installed on the host by its owner with the command the log names, never by the gate. Rerun: `./.gatekeeper/run check --gate rust/mutants`

## line-shift

Writes `.gatekeeper/baseline/rust-mutants.txt`:

```
src/a:b.rs: replace == with != in eat
src/lib.rs: replace add -> u32 with 0
```

Writes `.gatekeeper/config.toml`:

```
packs = ["rust"]
integration = "main"
pin = "checkout"

[rust.mutants]
paths = ["src/**"]
```

Writes `fake/missed.txt`:

```
src/lib.rs:40:5: replace add -> u32 with 0
src/a:b.rs:12:9: replace == with != in eat
```

The gate passes.

## missing-tool

Writes `.gatekeeper/config.toml`:

```
packs = ["rust"]
integration = "main"
pin = "checkout"

[rust.mutants]
paths = ["src/**"]
```

With the environment:

```
FAKE_MISSING=cargo-mutants
```

The gate fails and its log prints `cargo-mutants is missing: the host's owner installs it with `cargo install cargo-mutants --locked --version 27.1.0``.

Fix: a new survivor names code no test checks: add a test that fails under that mutant; a stale line goes from .gatekeeper/baseline/rust-mutants.txt (delete it, or ./.gatekeeper/run baseline rust/mutants); a missing tool is installed on the host by its owner with the command the log names, never by the gate. Rerun: `./.gatekeeper/run check --gate rust/mutants`

## new-survivor

Writes `.gatekeeper/baseline/rust-mutants.txt`:

```
src/lib.rs: replace add -> u32 with 0
```

Writes `.gatekeeper/config.toml`:

```
packs = ["rust"]
integration = "main"
pin = "checkout"

[rust.mutants]
paths = ["src/**"]
```

Writes `fake/missed.txt`:

```
src/lib.rs:3:5: replace add -> u32 with 0
src/lib.rs:9:11: replace < with <= in eat
```

The gate fails and its log prints `src/lib.rs: replace < with <= in eat`.

Fix: a new survivor names code no test checks: add a test that fails under that mutant; a stale line goes from .gatekeeper/baseline/rust-mutants.txt (delete it, or ./.gatekeeper/run baseline rust/mutants); a missing tool is installed on the host by its owner with the command the log names, never by the gate. Rerun: `./.gatekeeper/run check --gate rust/mutants`

## no-new-survivors

Writes `.gatekeeper/baseline/rust-mutants.txt`:

```
src/lib.rs: replace + with - in add
src/lib.rs: replace add -> u32 with 0
```

Writes `.gatekeeper/config.toml`:

```
packs = ["rust"]
integration = "main"
pin = "checkout"

[rust.mutants]
paths = ["src/**"]
```

Writes `fake/caught.txt`:

```
src/lib.rs:8:5: replace mul -> u32 with 1
```

Writes `fake/missed.txt`:

```
src/lib.rs:3:5: replace add -> u32 with 0
src/lib.rs:3:7: replace + with - in add
```

The gate passes.

## off

Writes `.gatekeeper/config.toml`:

```
packs = ["rust"]
integration = "main"
pin = "checkout"
```

The gate passes.

## shrunk-baseline

Writes `.gatekeeper/baseline/rust-mutants.txt`:

```
src/lib.rs: replace + with - in add
src/lib.rs: replace add -> u32 with 0
```

Writes `.gatekeeper/config.toml`:

```
packs = ["rust"]
integration = "main"
pin = "checkout"

[rust.mutants]
paths = ["src/**"]
```

Writes `fake/caught.txt`:

```
src/lib.rs:3:7: replace + with - in add
```

Writes `fake/missed.txt`:

```
src/lib.rs:3:5: replace add -> u32 with 0
```

The gate fails and its log prints `stale: shrink the baseline (./.gatekeeper/run baseline rust/mutants): src/lib.rs: replace + with - in add`.

Fix: a new survivor names code no test checks: add a test that fails under that mutant; a stale line goes from .gatekeeper/baseline/rust-mutants.txt (delete it, or ./.gatekeeper/run baseline rust/mutants); a missing tool is installed on the host by its owner with the command the log names, never by the gate. Rerun: `./.gatekeeper/run check --gate rust/mutants`

## tests-fail-unmutated

Writes `.gatekeeper/config.toml`:

```
packs = ["rust"]
integration = "main"
pin = "checkout"

[rust.mutants]
paths = ["src/**"]
```

With the environment:

```
FAKE_EXIT=4
```

The gate fails and its log prints `the tests fail without mutation: fix them before mutants can be judged`.

Fix: a new survivor names code no test checks: add a test that fails under that mutant; a stale line goes from .gatekeeper/baseline/rust-mutants.txt (delete it, or ./.gatekeeper/run baseline rust/mutants); a missing tool is installed on the host by its owner with the command the log names, never by the gate. Rerun: `./.gatekeeper/run check --gate rust/mutants`

## twins

Writes `.gatekeeper/baseline/rust-mutants.txt`:

```
src/lib.rs: replace == with != in eat
```

Writes `.gatekeeper/config.toml`:

```
packs = ["rust"]
integration = "main"
pin = "checkout"

[rust.mutants]
paths = ["src/**"]
```

Writes `fake/missed.txt`:

```
src/lib.rs:52:9: replace == with != in eat
src/lib.rs:41:17: replace == with != in eat
```

The gate fails and its log prints `src/lib.rs: replace == with != in eat #2`.

Fix: a new survivor names code no test checks: add a test that fails under that mutant; a stale line goes from .gatekeeper/baseline/rust-mutants.txt (delete it, or ./.gatekeeper/run baseline rust/mutants); a missing tool is installed on the host by its owner with the command the log names, never by the gate. Rerun: `./.gatekeeper/run check --gate rust/mutants`

## wrong-version

Writes `.gatekeeper/config.toml`:

```
packs = ["rust"]
integration = "main"
pin = "checkout"

[rust.mutants]
paths = ["src/**"]
```

With the environment:

```
FAKE_VERSION=26.0.0
```

The gate fails and its log prints `cargo-mutants 26.0.0 is not the pinned 27.1.0: the host's owner installs it with `cargo install cargo-mutants --locked --version 27.1.0``.

Fix: a new survivor names code no test checks: add a test that fails under that mutant; a stale line goes from .gatekeeper/baseline/rust-mutants.txt (delete it, or ./.gatekeeper/run baseline rust/mutants); a missing tool is installed on the host by its owner with the command the log names, never by the gate. Rerun: `./.gatekeeper/run check --gate rust/mutants`
