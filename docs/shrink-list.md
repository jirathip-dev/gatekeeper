# Shrink-only lists

`core/shrink-list` holds legacy files and optional command counts to a checked-in list that only shrinks, down to zero.
With no `[shrink]` table in `.gatekeeper/config.toml`, it lists nothing and passes.

## Config

In `.gatekeeper/config.toml`:

```toml
[[shrink.list]]
name = "swiftui"
globs = ["apps/apple/**/*.swift"]
exclude = ["apps/apple/**/Generated/**"]
list = ".gatekeeper/shrink/swiftui.txt"

[[shrink.list]]
name = "css"
globs = ["web/**/*.css"]
list = ".gatekeeper/shrink/css.txt"

[[shrink.count]]
name = "app-kinds"
run = "sh scripts/count-app-kinds.sh"
```

## Rules

- **`[[shrink.list]]`**: every non-gitignored file matching `globs` (and not `exclude`) must appear in `list` (one repo-relative path per line; blank lines and `#` comments are ignored; `list` itself cannot match its own `globs` unless excluded). A new matching file not on `list` fails; a listed path that no longer exists or matches fails as stale until removed from `list`. When the last file is deleted and removed, an empty `list` passes at zero and keeps guarding against new matches.
- **`[[shrink.count]]`**: `run` prints a single non-negative integer held under the lowest ceiling in `ci/ratchet/shrink-<name>.d/` (step `1`, down to `0`). A higher count fails; a lower count fails until `./.gatekeeper/run baseline core/shrink-list` writes a lower ceiling file.
- **Baselines and raises**: `./.gatekeeper/run baseline core/shrink-list` creates a missing `list` or first ceiling once, then only shrinks lists and lowers ceilings (measuring every count before writing anything). `core/ratchet` compares against the `[shrink]` config where the PR left its base branch and fails any PR that grows a list (even when moving `list =`), drops, renames or loosens a `[[shrink.list]]` or `[[shrink.count]]` entry, or edits, deletes or raises a ceiling file unless a commit carries `Ratchet: shrink-<name> <old> → <new> (#issue, q<N>)`.
