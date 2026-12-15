# Shapes

Nothing new is built. These are the shapes the ruling reads, so a later report or issue can check them.

## The plan line

`plan` prints one tab-separated line per tool file with a `[build]` table. `build` and `stage` both read it.

```
type PlanLine = {
  tag: string      // "tool-<name>-<version>-<key>", key = sha256(json([version, build with $REPO_ROOT as $GITHUB_WORKSPACE]))[:12]
  name: string     // the tool file's stem
  version: string
  path: string     // "packs/<pack>/tools/<name>.toml"
  bin: string      // [build].bin
  targets: string  // space-separated triples
}
```

The `$GITHUB_WORKSPACE` swap in the key keeps anti-slop-swift's published tag after #336 renamed the variable.
It is not migration code: a key is a hash of the recipe, so dropping the swap changes the tag of every tool
whose script names `$REPO_ROOT`. It stays.

## The channel, today

```
download = "https://github.com/jirathip-dev/gatekeeper/releases/download"   // pins, published, the printed pin
gitlab   = two GitLab generic-package roots                                // copy only
forge    = "$HOME/forge/releases/gatekeeper/tools"                         // stage's folder, one per tag
```

## A tool tag's states

```mermaid
stateDiagram-v2
  [*] --> Unbuilt: a [build] tool file whose tag is neither pinned on GitHub nor published
  [*] --> PinnedOnGitLab: pinned before #352, its url on GitHub, the release not there yet
  Unbuilt --> Built: build on the mac host (dist/<tag>/meta)
  Unbuilt --> Unbuilt: a target the host lacks (reported, skipped)
  Built --> Staged: stage, built(): SHA256SUMS, put, the pin printed
  PinnedOnGitLab --> Staged: stage, copy(): each archive matches its pinned sha256
  PinnedOnGitLab --> PinnedOnGitLab: an archive's sha256 differs (refused, exit 1)
  Staged --> Published: gh release create --latest=false
  Published --> [*]: build and stage skip it from then on
```

`PinnedOnGitLab` has four members today and gets no new ones: every pin printed since #352 points at a
GitHub release that `stage` creates. After one stage run on main all four are `Published`, and the
`PinnedOnGitLab --> Staged` edge (`copy`, `$gitlab`) has nothing left to do.
