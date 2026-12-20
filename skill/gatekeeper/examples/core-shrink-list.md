# core/shrink-list: what a failure looks like

Each case is one change on the pack's fixture repo. `gatekeeper selftest` runs every case and fails unless the gate fails on it printing the line shown, so these examples cannot go stale.

## count-over

Writes `.gatekeeper/config.toml`:

```
packs = ["core"]
integration = "main"
pin = "checkout"

[[shrink.count]]
name = "app-kinds"
run = "printf '3\n'"
```

Writes `ci/ratchet/shrink-app-kinds.d/2026-12-20-2.toml`:

```
ceiling = 2
```

The gate fails and its log prints `shrink-app-kinds: 3 items, over the ceiling 2`.

Fix: delete the new file or stale entry (./.gatekeeper/run baseline core/shrink-list shrinks a list and lowers a count); a raise needs `Ratchet: shrink-<name> <old> → <new> (#issue, q<N>)`. Rerun: `./.gatekeeper/run check --gate core/shrink-list`

## count-stale

Writes `.gatekeeper/config.toml`:

```
packs = ["core"]
integration = "main"
pin = "checkout"

[[shrink.count]]
name = "app-kinds"
run = "printf '1\n'"
```

Writes `ci/ratchet/shrink-app-kinds.d/2026-12-20-2.toml`:

```
ceiling = 2
```

The gate fails and its log prints `shrink-app-kinds: 1 items, a step under the ceiling 2`.

Fix: delete the new file or stale entry (./.gatekeeper/run baseline core/shrink-list shrinks a list and lowers a count); a raise needs `Ratchet: shrink-<name> <old> → <new> (#issue, q<N>)`. Rerun: `./.gatekeeper/run check --gate core/shrink-list`

## count-zero

Writes `.gatekeeper/config.toml`:

```
packs = ["core"]
integration = "main"
pin = "checkout"

[[shrink.count]]
name = "app-kinds"
run = "printf '0\n'"
```

Writes `ci/ratchet/shrink-app-kinds.d/2026-12-20-0.toml`:

```
ceiling = 0
```

The gate passes and its log prints `shrink-app-kinds 0 items / ceiling 0`.

## deleted-removed

Writes `.gatekeeper/config.toml`:

```
packs = ["core"]
integration = "main"
pin = "checkout"

[[shrink.list]]
name = "legacy"
globs = ["lib/**/*.rs"]
list = "ci/legacy.txt"
```

Writes `ci/legacy.txt`:

```
lib/cli.rs
```

Removes `lib/old.rs`.

The gate passes and its log prints `legacy 1 files`.

## down-to-zero

Writes `.gatekeeper/config.toml`:

```
packs = ["core"]
integration = "main"
pin = "checkout"

[[shrink.list]]
name = "css"
globs = ["web/**/*.css"]
list = "ci/legacy-css.txt"
```

Writes `ci/legacy-css.txt`:

```

```

The gate passes and its log prints `css 0 files`.

## excluded-ignored

Writes `.gatekeeper/config.toml`:

```
packs = ["core"]
integration = "main"
pin = "checkout"

[[shrink.list]]
name = "css"
globs = ["web/**/*.css"]
exclude = ["web/gen/**"]
list = "ci/legacy-css.txt"
```

Writes `ci/legacy-css.txt`:

```
web/old.css
```

Writes `web/gen/out.css`:

```
.gen {}
```

Writes `web/old.css`:

```
.old {}
```

The gate passes and its log prints `css 1 files`.

## missing-list

Writes `.gatekeeper/config.toml`:

```
packs = ["core"]
integration = "main"
pin = "checkout"

[[shrink.list]]
name = "css"
globs = ["web/**/*.css"]
list = "ci/missing.txt"
```

Writes `web/old.css`:

```
.old {}
```

The gate fails and its log prints `css: missing list file ci/missing.txt`.

Fix: delete the new file or stale entry (./.gatekeeper/run baseline core/shrink-list shrinks a list and lowers a count); a raise needs `Ratchet: shrink-<name> <old> → <new> (#issue, q<N>)`. Rerun: `./.gatekeeper/run check --gate core/shrink-list`

## new-file

Writes `.gatekeeper/config.toml`:

```
packs = ["core"]
integration = "main"
pin = "checkout"

[[shrink.list]]
name = "css"
globs = ["web/**/*.css"]
list = "ci/legacy-css.txt"
```

Writes `ci/legacy-css.txt`:

```
web/old.css
```

Writes `web/new.css`:

```
.new {}
```

Writes `web/old.css`:

```
.old {}
```

The gate fails and its log prints `css: web/new.css is not on ci/legacy-css.txt`.

Fix: delete the new file or stale entry (./.gatekeeper/run baseline core/shrink-list shrinks a list and lowers a count); a raise needs `Ratchet: shrink-<name> <old> → <new> (#issue, q<N>)`. Rerun: `./.gatekeeper/run check --gate core/shrink-list`

## no-table

The gate passes and its log prints `no [shrink]: nothing is listed`.

## stale-entry

Writes `.gatekeeper/config.toml`:

```
packs = ["core"]
integration = "main"
pin = "checkout"

[[shrink.list]]
name = "legacy"
globs = ["lib/**/*.rs"]
list = "ci/legacy.txt"
```

Writes `ci/legacy.txt`:

```
lib/cli.rs
lib/old.rs
```

Removes `lib/old.rs`.

The gate fails and its log prints `legacy: stale entry in ci/legacy.txt: lib/old.rs`.

Fix: delete the new file or stale entry (./.gatekeeper/run baseline core/shrink-list shrinks a list and lowers a count); a raise needs `Ratchet: shrink-<name> <old> → <new> (#issue, q<N>)`. Rerun: `./.gatekeeper/run check --gate core/shrink-list`
