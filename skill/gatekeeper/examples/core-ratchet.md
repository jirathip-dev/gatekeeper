# core/ratchet: what a failure looks like

Each case is one change on the pack's fixture repo. `gatekeeper selftest` runs every case and fails unless the gate fails on it printing the line shown, so these examples cannot go stale.

## behind-a-changed-held-file

After the branch left it, the base writes `laws/sample.txt`:

```
the sample law's proof, reworded with the owner's yes
```

Writes `lib/cli.rs`:

```
struct Args {
    old_flag: bool,
}
// edited
```

Commits with the message:

```
cli: a change of its own
```

The gate passes.

## behind-a-changed-law

After the branch left it, the base writes `.gatekeeper/gates/law-sample.toml`:

```
about = "L1: the sample never changes"
fix = "keep the sample as it is"
budget_secs = 5
run = "true"

[law]
holds = ["laws/*.txt", "docs/*.md"]
```

Writes `lib/cli.rs`:

```
struct Args {
    old_flag: bool,
}
// edited
```

Commits with the message:

```
cli: a change of its own
```

The gate passes.

## behind-a-law-turned-on

On the base, writes `.gatekeeper/config.toml`:

```
packs = ["core"]
integration = "main"
pin = "checkout"

[off]
"local/law-sample" = "too slow"
```

After the branch left it, the base writes `.gatekeeper/config.toml`:

```
packs = ["core"]
integration = "main"
pin = "checkout"
```

Writes `lib/cli.rs`:

```
struct Args {
    old_flag: bool,
}
// edited
```

Commits with the message:

```
cli: a change of its own
```

The gate passes.

## behind-a-moved-pin-list-grew

Writes `.gatekeeper/baseline/rust-dead-code.txt`:

```
crates/core/src/hosts.rs: pub fn held_slots: no other crate names it
```

After the branch left it, the base writes `.gatekeeper/config.toml`:

```
packs = ["core"]
integration = "main"
pin = "1.0.0"
```

Commits with the message:

```
core: list what the branch adds
```

The gate fails and its log prints `.gatekeeper/baseline/rust-dead-code.txt: 1 line added`.

Fix: fix the new finding instead of listing it; a raise is the owner's decision, its commit carries `Ratchet: <pack/gate> <old> → <new> (#issue, q<N>)`; a law changes with the owner's decision, its commit carries `Law: <pack>/<gate> (#issue, q<N>)`. Rerun: `./.gatekeeper/run check --gate core/ratchet`

## behind-a-new-law-that-holds-the-file

After the branch left it, the base writes `.gatekeeper/gates/law-new.toml`:

```
about = "L2: a new law"
fix = "keep it"
budget_secs = 5
run = "true"

[law]
holds = ["lib/cli.rs"]
```

Writes `lib/cli.rs`:

```
struct Args {
    old_flag: bool,
}
// edited
```

Commits with the message:

```
cli: edit what the base now holds
```

The gate fails and its log prints `lib/cli.rs: held by law local/law-new`.

Fix: fix the new finding instead of listing it; a raise is the owner's decision, its commit carries `Ratchet: <pack/gate> <old> → <new> (#issue, q<N>)`; a law changes with the owner's decision, its commit carries `Law: <pack>/<gate> (#issue, q<N>)`. Rerun: `./.gatekeeper/run check --gate core/ratchet`

## behind-and-held-file-edited

After the branch left it, the base writes `laws/sample.txt`:

```
the sample law's proof, reworded with the owner's yes
```

Writes `laws/sample.txt`:

```
the branch's own proof
```

Commits with the message:

```
laws: reword the proof
```

The gate fails and its log prints `laws/sample.txt: held by law local/law-sample`.

Fix: fix the new finding instead of listing it; a raise is the owner's decision, its commit carries `Ratchet: <pack/gate> <old> → <new> (#issue, q<N>)`; a law changes with the owner's decision, its commit carries `Law: <pack>/<gate> (#issue, q<N>)`. Rerun: `./.gatekeeper/run check --gate core/ratchet`

## behind-and-law-edited

Writes `.gatekeeper/gates/law-sample.toml`:

```
about = "L1: the sample never changes"
fix = "keep the sample as it is"
budget_secs = 5
run = "true"

[law]
holds = ["laws/s*.txt"]
```

After the branch left it, the base writes `lib/cli.rs`:

```
struct Args {
    old_flag: bool,
}
// edited
```

Commits with the message:

```
laws: hold less
```

The gate fails and its log prints `.gatekeeper/gates/law-sample.toml: a law changed`.

Fix: fix the new finding instead of listing it; a raise is the owner's decision, its commit carries `Ratchet: <pack/gate> <old> → <new> (#issue, q<N>)`; a law changes with the owner's decision, its commit carries `Law: <pack>/<gate> (#issue, q<N>)`. Rerun: `./.gatekeeper/run check --gate core/ratchet`

## behind-and-law-turned-off

Writes `.gatekeeper/config.toml`:

```
packs = ["core"]
integration = "main"
pin = "checkout"

[off]
"local/law-sample" = "too slow"
```

After the branch left it, the base writes `lib/cli.rs`:

```
struct Args {
    old_flag: bool,
}
// edited
```

Commits with the message:

```
laws: turn the sample law off
```

The gate fails and its log prints `.gatekeeper/config.toml: [off] names law local/law-sample`.

Fix: fix the new finding instead of listing it; a raise is the owner's decision, its commit carries `Ratchet: <pack/gate> <old> → <new> (#issue, q<N>)`; a law changes with the owner's decision, its commit carries `Law: <pack>/<gate> (#issue, q<N>)`. Rerun: `./.gatekeeper/run check --gate core/ratchet`

## behind-lower-ratchets

On the base, writes `.gatekeeper/baseline/rust-dead-code.txt`:

```
crates/core/src/hosts.rs: pub fn held_slots: no other crate names it
crates/core/src/hosts.rs: pub fn free_slots: no other crate names it
```

After the branch left it, the base writes `.gatekeeper/baseline/rust-dead-code.txt`:

```
crates/core/src/hosts.rs: pub fn held_slots: no other crate names it
```

After the branch left it, the base writes `.gatekeeper/config.toml`:

```
packs = ["core"]
integration = "main"
pin = "checkout"

[[shrink.list]]
name = "legacy-css"
globs = ["web/**/*.css"]
list = "ci/legacy-css.txt"
```

After the branch left it, the base writes `ci/legacy-css.txt`:

```

```

After the branch left it, the base writes `ci/ratchet/surface-verb.d/2026-11-27-1.toml`:

```
ceiling = 1
```

Writes `lib/cli.rs`:

```
struct Args {
    old_flag: bool,
}
// edited
```

Commits with the message:

```
cli: a change of its own
```

The gate passes.

## ceiling-deleted

Commits with the message:

```
duplication: drop the ceiling
```

Removes `ci/ratchet/duplication.d/2026-11-26-0.toml`.

The gate fails and its log prints `ci/ratchet/duplication.d/2026-11-26-0.toml: a ceiling file is never edited or deleted`.

Fix: fix the new finding instead of listing it; a raise is the owner's decision, its commit carries `Ratchet: <pack/gate> <old> → <new> (#issue, q<N>)`; a law changes with the owner's decision, its commit carries `Law: <pack>/<gate> (#issue, q<N>)`. Rerun: `./.gatekeeper/run check --gate core/ratchet`

## ceiling-edited

Writes `ci/ratchet/duplication.d/2026-11-26-0.toml`:

```
ceiling = 10
```

Commits with the message:

```
duplication: raise the ceiling by hand
```

The gate fails and its log prints `ci/ratchet/duplication.d/2026-11-26-0.toml: a ceiling file is never edited or deleted`.

Fix: fix the new finding instead of listing it; a raise is the owner's decision, its commit carries `Ratchet: <pack/gate> <old> → <new> (#issue, q<N>)`; a law changes with the owner's decision, its commit carries `Law: <pack>/<gate> (#issue, q<N>)`. Rerun: `./.gatekeeper/run check --gate core/ratchet`

## held-at-head-edited

Writes `.gatekeeper/gates/law-new.toml`:

```
about = "L2: a new law"
fix = "keep it"
budget_secs = 5
run = "true"

[law]
holds = ["lib/cli.rs"]
```

Writes `lib/cli.rs`:

```
struct Args {
    old_flag: bool,
}
// edited
```

Commits with the message:

```
laws: add a law over the cli and edit it
```

The gate fails and its log prints `lib/cli.rs: held by law local/law-new`.

Fix: fix the new finding instead of listing it; a raise is the owner's decision, its commit carries `Ratchet: <pack/gate> <old> → <new> (#issue, q<N>)`; a law changes with the owner's decision, its commit carries `Law: <pack>/<gate> (#issue, q<N>)`. Rerun: `./.gatekeeper/run check --gate core/ratchet`

## held-file-deleted

Writes `laws/other.txt`:

```
another proof
```

Commits with the message:

```
laws: drop the proof
```

Removes `laws/sample.txt`.

The gate fails and its log prints `laws/sample.txt: held by law local/law-sample`.

Fix: fix the new finding instead of listing it; a raise is the owner's decision, its commit carries `Ratchet: <pack/gate> <old> → <new> (#issue, q<N>)`; a law changes with the owner's decision, its commit carries `Law: <pack>/<gate> (#issue, q<N>)`. Rerun: `./.gatekeeper/run check --gate core/ratchet`

## held-file-edited

Writes `laws/sample.txt`:

```
a reworded proof
```

Commits with the message:

```
laws: reword the proof
```

The gate fails and its log prints `laws/sample.txt: held by law local/law-sample`.

Fix: fix the new finding instead of listing it; a raise is the owner's decision, its commit carries `Ratchet: <pack/gate> <old> → <new> (#issue, q<N>)`; a law changes with the owner's decision, its commit carries `Law: <pack>/<gate> (#issue, q<N>)`. Rerun: `./.gatekeeper/run check --gate core/ratchet`

## law-changed-with-pin-moved

Writes `.gatekeeper/config.toml`:

```
packs = ["core"]
integration = "main"

[pin]
version = "1.16.0"
aarch64-apple-darwin = "0000000000000000000000000000000000000000000000000000000000000000"
x86_64-unknown-linux-gnu = "0000000000000000000000000000000000000000000000000000000000000000"
```

Writes `laws/sample.txt`:

```
a reworded proof
```

Commits with the message:

```
pin: bump gatekeeper and reword the proof
```

The gate fails and its log prints `laws/sample.txt: held by law local/law-sample`.

Fix: fix the new finding instead of listing it; a raise is the owner's decision, its commit carries `Ratchet: <pack/gate> <old> → <new> (#issue, q<N>)`; a law changes with the owner's decision, its commit carries `Law: <pack>/<gate> (#issue, q<N>)`. Rerun: `./.gatekeeper/run check --gate core/ratchet`

## law-changed-with-trailer

Writes `.gatekeeper/gates/law-sample.toml`:

```
about = "L1: the sample never changes"
fix = "keep the sample as it is"
budget_secs = 6
run = "true"

[law]
holds = ["laws/*.txt"]
```

Writes `laws/sample.txt`:

```
a reworded proof
```

Commits with the message:

```
laws: the owner reworded the sample law

Law: local/law-sample (#314, q1)
```

The gate passes.

## law-gate-added

Writes `.gatekeeper/gates/law-new.toml`:

```
about = "L2: a new law"
fix = "keep it"
budget_secs = 5
run = "true"

[law]
holds = ["lib/cli.rs"]
```

Commits with the message:

```
laws: add a law
```

The gate fails and its log prints `.gatekeeper/gates/law-new.toml: a law changed; a law changes with the owner's decision (a commit carries `Law: local/law-new (#issue, q<N>)`)`.

Fix: fix the new finding instead of listing it; a raise is the owner's decision, its commit carries `Ratchet: <pack/gate> <old> → <new> (#issue, q<N>)`; a law changes with the owner's decision, its commit carries `Law: <pack>/<gate> (#issue, q<N>)`. Rerun: `./.gatekeeper/run check --gate core/ratchet`

## law-gate-deleted

Commits with the message:

```
laws: drop the sample law
```

Removes `.gatekeeper/gates/law-sample.toml`.

The gate fails and its log prints `.gatekeeper/gates/law-sample.toml: a law changed`.

Fix: fix the new finding instead of listing it; a raise is the owner's decision, its commit carries `Ratchet: <pack/gate> <old> → <new> (#issue, q<N>)`; a law changes with the owner's decision, its commit carries `Law: <pack>/<gate> (#issue, q<N>)`. Rerun: `./.gatekeeper/run check --gate core/ratchet`

## law-gate-edited

Writes `.gatekeeper/gates/law-sample.toml`:

```
about = "L1: the sample never changes"
fix = "keep the sample as it is"
budget_secs = 6
run = "true"

[law]
holds = ["laws/*.txt"]
```

Commits with the message:

```
laws: loosen the sample law
```

The gate fails and its log prints `.gatekeeper/gates/law-sample.toml: a law changed`.

Fix: fix the new finding instead of listing it; a raise is the owner's decision, its commit carries `Ratchet: <pack/gate> <old> → <new> (#issue, q<N>)`; a law changes with the owner's decision, its commit carries `Law: <pack>/<gate> (#issue, q<N>)`. Rerun: `./.gatekeeper/run check --gate core/ratchet`

## law-trailer-clears-only-its-law

Writes `.gatekeeper/gates/law-new.toml`:

```
about = "L2: a new law"
fix = "keep it"
budget_secs = 5
run = "true"

[law]
holds = ["lib/cli.rs"]
```

Writes `laws/sample.txt`:

```
a reworded proof
```

Commits with the message:

```
laws: reword the sample and add a law

Law: local/law-sample (#314, q1)
```

The gate fails and its log prints `.gatekeeper/gates/law-new.toml: a law changed`.

Fix: fix the new finding instead of listing it; a raise is the owner's decision, its commit carries `Ratchet: <pack/gate> <old> → <new> (#issue, q<N>)`; a law changes with the owner's decision, its commit carries `Law: <pack>/<gate> (#issue, q<N>)`. Rerun: `./.gatekeeper/run check --gate core/ratchet`

## law-turned-off

Writes `.gatekeeper/config.toml`:

```
packs = ["core"]
integration = "main"
pin = "checkout"

[off]
"local/law-sample" = "too slow"
```

Commits with the message:

```
laws: turn the sample law off
```

The gate fails and its log prints `.gatekeeper/config.toml: [off] names law local/law-sample`.

Fix: fix the new finding instead of listing it; a raise is the owner's decision, its commit carries `Ratchet: <pack/gate> <old> → <new> (#issue, q<N>)`; a law changes with the owner's decision, its commit carries `Law: <pack>/<gate> (#issue, q<N>)`. Rerun: `./.gatekeeper/run check --gate core/ratchet`

## list-grew

Writes `.gatekeeper/baseline/rust-dead-code.txt`:

```
crates/core/src/hosts.rs: pub fn held_slots: no other crate names it
```

Commits with the message:

```
dead code: list a new finding
```

The gate fails and its log prints `.gatekeeper/baseline/rust-dead-code.txt: 1 line added; a list only shrinks`.

Fix: fix the new finding instead of listing it; a raise is the owner's decision, its commit carries `Ratchet: <pack/gate> <old> → <new> (#issue, q<N>)`; a law changes with the owner's decision, its commit carries `Law: <pack>/<gate> (#issue, q<N>)`. Rerun: `./.gatekeeper/run check --gate core/ratchet`

## list-grew-with-pin-moved

Writes `.gatekeeper/baseline/rust-dead-code.txt`:

```
crates/core/src/hosts.rs: pub fn held_slots: no other crate names it
```

Writes `.gatekeeper/config.toml`:

```
packs = ["core"]
integration = "main"

[pin]
version = "1.16.0"
aarch64-apple-darwin = "0000000000000000000000000000000000000000000000000000000000000000"
x86_64-unknown-linux-gnu = "0000000000000000000000000000000000000000000000000000000000000000"
```

Commits with the message:

```
pin: bump gatekeeper
```

The gate passes.

## list-grew-with-trailer

Writes `.gatekeeper/baseline/rust-dead-code.txt`:

```
crates/core/src/hosts.rs: pub fn held_slots: no other crate names it
```

Commits with the message:

```
dead code: list a new finding

Ratchet: rust/dead-code 0 → 1 (#5, q7)
```

The gate passes.

## local-gate-list-grew

Writes `.gatekeeper/baseline/local-floor.txt`:

```
deny.toml: bans.wildcards is "allow"
```

Commits with the message:

```
floor: list a finding
```

The gate passes.

## new-file-not-lower

Writes `ci/ratchet/duplication.d/2026-11-27-10.toml`:

```
ceiling = 10
```

Commits with the message:

```
duplication: a higher ceiling beside the old one
```

The gate fails and its log prints `ci/ratchet/duplication.d/2026-11-27-10.toml: ceiling 10 is not under the base's ceiling 0: a ceiling only falls`.

Fix: fix the new finding instead of listing it; a raise is the owner's decision, its commit carries `Ratchet: <pack/gate> <old> → <new> (#issue, q<N>)`; a law changes with the owner's decision, its commit carries `Law: <pack>/<gate> (#issue, q<N>)`. Rerun: `./.gatekeeper/run check --gate core/ratchet`

## old-cap-files-are-ignored

Writes `ci/cap.d/2026-11-27-200.toml`:

```
line_cap = 200
```

Writes `ci/cap.toml`:

```
[fleet.fixture]
line_cap = 100
```

Commits with the message:

```
cap: raise the line cap

Cap: 100 → 200 (#5, q7)
```

The gate passes.

## raised-with-trailer

Writes `ci/ratchet/duplication.d/2026-11-27-10.toml`:

```
ceiling = 10
```

Commits with the message:

```
duplication: the owner raised the ceiling

Ratchet: duplication 0 → 10 (#5, q7)
```

Removes `ci/ratchet/duplication.d/2026-11-26-0.toml`.

The gate passes.

## shrink-list-moved

Writes `.gatekeeper/config.toml`:

```
packs = ["core"]
integration = "main"
pin = "checkout"

[[shrink.list]]
name = "css"
globs = ["web/**/*.css"]
list = "ci/legacy-css-v2.txt"
```

On the base, writes `.gatekeeper/config.toml`:

```
packs = ["core"]
integration = "main"
pin = "checkout"

[[shrink.list]]
name = "css"
globs = ["web/**/*.css"]
list = "ci/legacy-css.txt"
```

On the base, writes `ci/legacy-css.txt`:

```
web/old.css
```

On the base, writes `web/old.css`:

```
.old {}
```

Writes `ci/legacy-css-v2.txt`:

```
web/old.css
web/new.css
```

Commits with the message:

```
css: move shrink list with a new file
```

Writes `web/new.css`:

```
.new {}
```

The gate fails and its log prints `ci/legacy-css-v2.txt: 1 line added; a list only shrinks`.

Fix: fix the new finding instead of listing it; a raise is the owner's decision, its commit carries `Ratchet: <pack/gate> <old> → <new> (#issue, q<N>)`; a law changes with the owner's decision, its commit carries `Law: <pack>/<gate> (#issue, q<N>)`. Rerun: `./.gatekeeper/run check --gate core/ratchet`

## surface-raised-with-trailer

Writes `ci/ratchet/surface-verb.d/2026-11-27-3.toml`:

```
ceiling = 3
```

Commits with the message:

```
surface: the owner approved a new verb

Ratchet: surface-verb 2 → 3 (#5, q7)
```

Removes `ci/ratchet/surface-verb.d/2026-11-26-2.toml`.

The gate passes.

## surface-raised-without-trailer

Writes `ci/ratchet/surface-verb.d/2026-11-27-3.toml`:

```
ceiling = 3
```

Commits with the message:

```
surface: a new verb

Ratchet: duplication 2 → 3 (#5, q7)
```

Removes `ci/ratchet/surface-verb.d/2026-11-26-2.toml`.

The gate fails and its log prints `ci/ratchet/surface-verb.d/2026-11-26-2.toml: a ceiling file is never edited or deleted; lower it with a new file (a raise carries `Ratchet: surface-verb <old> → <new> (#issue, q<N>)`)`.

Fix: fix the new finding instead of listing it; a raise is the owner's decision, its commit carries `Ratchet: <pack/gate> <old> → <new> (#issue, q<N>)`; a law changes with the owner's decision, its commit carries `Law: <pack>/<gate> (#issue, q<N>)`. Rerun: `./.gatekeeper/run check --gate core/ratchet`

## trailer-names-another-count

Writes `.gatekeeper/baseline/rust-dead-code.txt`:

```
crates/core/src/hosts.rs: pub fn held_slots: no other crate names it
```

Commits with the message:

```
dead code: list a new finding

Ratchet: rust/complexity 0 → 1 (#5, q7)
```

The gate fails and its log prints `.gatekeeper/baseline/rust-dead-code.txt: 1 line added; a list only shrinks`.

Fix: fix the new finding instead of listing it; a raise is the owner's decision, its commit carries `Ratchet: <pack/gate> <old> → <new> (#issue, q<N>)`; a law changes with the owner's decision, its commit carries `Law: <pack>/<gate> (#issue, q<N>)`. Rerun: `./.gatekeeper/run check --gate core/ratchet`
