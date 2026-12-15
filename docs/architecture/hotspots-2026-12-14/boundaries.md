# Boundaries

## Inside the script

| Step | Calls | Never calls |
|---|---|---|
| `build` | `plan`, `pinned`, `published` | `put`, `copy`, `built`, `gh` |
| `stage` | `plan`, `published`, `pinned`, `built`, `copy`, `gh release create` | a `[build]` script |
| `built`, `copy` | `put` | `gh`, each other |
| `plan`, `assets` | python's `tomllib` on the tool files | the network |

## Which part a change edits

| Change | Edits |
|---|---|
| a new tool, or a new version or recipe of one | `packs/<pack>/tools/<name>.toml` only; the folder is read by glob |
| a new variable for `[build]` scripts | the `build` line that runs `build.sh`, and that pack's tool file |
| a new publish channel | `download`, `published`, the `gh` line, and `scripts/release.sh`: a feature, judged as one |
| `copy`'s removal (the open question) | `copy`, `$gitlab`, the `elif pinned` arm, two tests in `crates/gatekeeper/tests/scripts/tools.rs`, one paragraph of `docs/releases/github.md` |

Nobody else calls the script. `.drover/pipelines/tools.toml` runs `build` and `stage`. The tests in
`crates/gatekeeper/tests/scripts/tools.rs` run it with `curl` and `gh` stubbed.

## The order of judging

The order kept by the earlier records (#174, 2026-12-04, #318), with one line added at the end:

1. A central list becomes a folder; a generated file is regenerated; docs and CI split by area.
2. A file a ban or rule names as the only place for something is shared, under a size limit.
3. A file a queued issue deletes is not marked.
4. A file an earlier record ruled on, with no new kind of edit since, keeps its ruling.
5. Once the issue that deletes a file's hot part has merged, what is left is judged at the next report.
6. **New:** a file whose counted pull requests are one finished migration, with no list in it, gets no layout
   change; its count starts again at the ruling.
