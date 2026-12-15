# Usage

How the work reads afterwards, first.

## The pull request for #358

The impl lane opens one pull request from `issue-358` with this folder only and runs the two commands from
`adr.md`, "How the pull request proves it". It edits no script, test or `.drover/` file. Its body says
`src/ net +0`.

## The next hotspots report

```
$ drover hotspots gatekeeper
```

It does not list `scripts/tools.sh` after this record is approved: drover counts the file's merges from the
ruling (drover #2371). If a later report lists it, its pull requests came after the ruling. A lane reads them first: a
channel move again, or the `copy` removal, is a feature that touched the file, not a list to fold.

## A new tool

```
packs/rust/tools/cargo-foo.toml     # new file with version and [build] or [asset.*]
```

`scripts/tools.sh` does not change. `build` finds it by glob, and `stage` prints its `[asset.*]` pin with a GitHub url.

## Removing `copy`, once the owner files it

```
for t in tool-anti-slop-swift-1.0.0-4adb00ead57d tool-farrier-git-04d7a80-cf97cf57a838 \
         tool-libde265-1.0.16-67bd6057854c tool-sqlx-cli-0.8.6-63de4c0c3b2e; do
  curl -fsSL -o /dev/null https://github.com/jirathip-dev/gatekeeper/releases/download/$t/SHA256SUMS || echo "$t not yet"
done
```

All four answer, so the pull request deletes what `boundaries.md` lists for it. `stage` then skips a pinned tag
that is not published, as it skips any tag it did not build.
