# Hotspots, the report of 2026-12-04: how the callers read (#301)

Read this first. These are the edits once the pull request lands; `adr.md` says why. The feature names in the
examples (`GATEKEEPER_ACTOR`, `retries`) are made up. #300 and #305 are open issues; #305 waits on #300.

## A pull request releases a version

```
 [workspace.package]
-version = "1.10.1"
+version = "1.11.0"
```

```
$ just gen       # writes Cargo.lock, the ratchet case's config, then the built skill, which quotes both
$ git add Cargo.toml Cargo.lock packs/core/fixtures/ratchet/list-grew-with-pin-moved skill/
```

- The version is typed once. Before, the ratchet case's `[pin]` was a second hand edit; a release that forgot it
  failed selftest with `.gatekeeper/config.toml: [pin] names 1.10.1, this gatekeeper is 1.11.0`.
- The case's config is never edited by hand. A hand edit fails `core/arch`: the file is not what the generator
  writes. The fix is `just gen`.

## A feature reads something new from the run's environment

As #184 did for a body edit. Unchanged; the file it opens is now marked.

```rust
// crates/gatekeeper/src/cli.rs: shared, 300 lines
/// Who started the run: `GATEKEEPER_ACTOR`.
pub fn actor() -> Option<String> { … }
```

- A value a check reads is a field of `Facts` in the model, as #174 decided. A value the plan or the run reads is
  one reader here. No verb reads the environment: the ban on `cmd/**` holds.

## A check needs a new input of the run

As #185 did for the projects a run covers.

```rust
// crates/gatekeeper-engine/src/run/cx.rs: shared, 200 lines
pub struct CheckCx<'a> {
    …
    pub retries: u8,
}
```

- A setting is `cx.config.<table>` and an environment value is `cx.facts.<name>`: neither opens this file. Only an
  input that is neither does.

## #300 removes the workflows, #305 the `ci` verb

```
$ git rm .github/workflows/ci.yml .github/workflows/gates.yml …      # #300
$ git rm crates/gatekeeper/src/cmd/ci.rs                              # #305, with the matrix in the engine's ci.rs
$ git grep -n 'workflows/ci.yml\|src/ci.rs\|cmd/ci.rs' .drover/arch.toml
$ echo $?                                                             # 1: nothing of this record's to take out
```

- Neither file is marked. A feature no longer tells a CI job anything: the fleet's check is one `check` process
  that runs every leg, shard and after-leg, so there is no matrix to add a key to.
- A value drover passes to a run is a flag, as #305 decides for `--ci`, read in the verb's own file. It opens
  `cli.rs` only when it is read from the environment.
- `cli.rs` shrinks under #305 and keeps its mark and its limit; #305 edits no line of `arch.toml` for it.
- The one line both this pull request and #300 touch is `shared` in `arch.toml`: this one adds three entries at
  its end, #300 takes `gates.yml` out of its middle. The second to merge keeps both edits.

## A shared file reaches its limit

`core/arch` fails the pull request that crosses it. That pull request first makes room, in a commit of its own, at
the split `boundaries.md` names for the file, then adds its lines. The limit does not move.

## The next report lists a file this record ruled on

```
| `crates/gatekeeper-engine/src/baseline.rs` | 5 | 0 | 0 |
```

- Marked files cannot be listed. One of the eight unmarked files can, until the day `README.md` gives.
- `ci.yml` or the engine's `ci.rs`, listed while #300 or #305 is still open: the answer is that issue, in one
  line. Listed after #305 for what is left of `ci.rs`: judged afresh.
- The lane reads the pull requests merged since 2026-12-04 that touched it. None, or only an edit of the file's
  own subject: the answer is this record's, in one line, and nothing is built.
- A new kind of edit (a second feature writing its own entry there) is judged afresh, by the order in
  `boundaries.md`.
