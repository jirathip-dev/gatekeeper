# ADR: hotspots week of 2026-11-30: six causes behind 25 files (#174)

## Summary

Decision: the 25 files are hot for six reasons, and each reason gets one fix. A release writes its version once.
The README becomes one page per area. Approved design records are frozen. A feature's settings reach its code
without passing through five shared files. Two lists that already have a folder are generated from it. Tests
stop repeating counts. Eight meeting-point files are marked shared under a size limit; one needs no change.
Slices: one pull request in five commits: release, docs, run inputs, tests, shared marks. No behaviour changes.
Open questions: one. The arch rules file can only become a folder if drover reads a folder: file that drover issue?

## Status

Proposed 2026-11-30 (architect lane). Nothing is built. Read `usage.md` first.

## Question

The report names 25 files, each in 5 to 11 of the last 66 merged pull requests. None had a predicted conflict or
an update round: the repo is ten days old and was built feature by feature, so every feature crossed the same
files. Which of them hold a list that each feature must write into, which are written by a tool, which are
meeting points by nature, and which are only remembered by the report's 14 days?

## What the code says first

| Cause | Files | What the pull requests did |
|---|---|---|
| A release is hand edits | `Cargo.toml`, `Cargo.lock`, `README.md` | All 13 pull requests on `Cargo.toml` and on `Cargo.lock` since G1 changed only the version: three lines in each. 8 of the 13 on `README.md` rewrote the version in the pin example. |
| The README is every area's page | `README.md` | 5 pull requests appended an upgrade note at one spot. The rest edited one area's section each. Its packs table lists 20 of the 28 gates: a hand list beside the generated `skill/gatekeeper/packs/`. |
| Records are edited after approval | five files under `docs/architecture/` | On 2026-11-29 nine pull requests (#152 to #168) reworded merged records after the line cap was removed; #163 undid #160. The docs gate checks a record's links only, so no check asked for any of it. |
| A setting crosses the spine | `run/cx.rs`, `cmd/check.rs`, `cli.rs`, `selftest.rs`, `baseline.rs`, the model's `lib.rs` | #170 gave one check the PR's head branch: 13 lines in 5 files, 8 places. A config table costs the same 8. `core/duplication` and `core/surface` load the config file a second time rather than pay it. |
| A list beside its own folder | the model's `lib.rs`, `baseline.rs` | `lib.rs` re-exports all 97 public names of its modules by hand, and is at 369 of 400 lines. `baseline::write` names the four checks that write their own baseline; each came with a pull request that added its branch. `plan::ci_only` names three of the four capabilities. |
| Tests repeat what a folder knows | `tests/perf.rs`, the engine's `tests/selftest.rs`, the cli's `tests/check.rs` | 8 pull requests changed the number of gates, a literal (`19` today). 3 added `<field>: None` to a `Gate` written out in 20 fields, 3 changed a fixture count. `tests/check.rs` is 728 lines; each feature appends its tests at the end. |
| A meeting point | `.drover/arch.toml`, `.gatekeeper/config.toml`, `gates.yml`, `plan.rs`, `run/gate.rs`, the model's `gate.rs` and `report.rs` | 12 of the 13 edits of `arch.toml` only add lines. The others each hold one thing a feature of a kind must name: its table, its CI folder, its skip rule, its layer, its gate-file key, its report field. |
| Nothing | `select/mod.rs` | Four of its five pull requests are its own feature's slices, the fifth is #70. One line since. |

- `core/arch` reads `frozen` from the base's `arch.toml` and judges each hunk: more lines added than removed
  fails. A file the pull request creates is exempt, and so is a file that matches a `[[collect]]` glob.
- It runs `generate` and compares bytes. A `shared` file must fall under a `[[size]]` rule, which counts the lines
  of any file, not only Rust.
- The wrapper builds with `--locked`: after a version bump nothing runs until `Cargo.lock` is rewritten.
- Tried on this host, cargo 1.100.1: with the version in one place, a bump and `cargo update --workspace --offline`
  change exactly the three version lines of `Cargo.lock`; a second run changes nothing.
- This repo has no `.drover/rules.md`. No open pull request touches these files.

## Options

**1. A release's version**

| Option | Verdict |
|---|---|
| A. Leave it; mark the three files shared | No. Seven hand-edited lines a release, and a lockfile fixed by hand. |
| B. Take the version from the tag; Cargo says `0.0.0` | No. `ci.yml` releases when main's version has no tag, and `[pin]` is checked against the built-in version. That changes how a release is made, which is the owner's call, not a hotspot's. |
| C. Write it once; the generator writes the lockfile | **Yes.** |

**2. The README**

| Option | Verdict |
|---|---|
| A. Mark it shared | No. It holds two lists (the upgrade notes, the packs table) and six areas. |
| B. Build it from topic files, as the skill is built | No. A second generated copy of the same prose; the skill is the generated reference already. |
| C. One page an area, one file an upgrade note; the README keeps intent and adoption, frozen | **Yes.** |

**3. Design records**

| Option | Verdict |
|---|---|
| A. Leave them | No. The next removal sweeps them again. |
| B. Keep them current, with a check | No. A record says what was decided then. The docs gate already stopped reading their paths. |
| C. Freeze a record once it is merged | **Yes.** |

**4. A run's inputs**

| Option | Verdict |
|---|---|
| A. Mark the five files shared | No. Eight places for one setting is the defect, not the nature of the files. |
| B. One file an input, with a generated struct | No. A generator for a struct of 16 fields. |
| C. The run carries the config whole, and one typed value for what the environment says | **Yes.** A setting is named where it is defined and where it is read. |

**5. The model's `lib.rs`**

| Option | Verdict |
|---|---|
| A. Mark it shared | No. It is full, and every name is written twice. |
| B. Hand-written `pub use x::*`, frozen | No. A new module still needs a line there. |
| C. A generated index, as `check/mod.rs` and `cmd/mod.rs` are | **Yes.** |

**6. The config's list of tables**

| Option | Verdict |
|---|---|
| A. A folder with a generated struct | No. The tables differ (required, optional, defaulted) and each is one line. |
| B. An open map each feature parses for itself | No. It gives up "an unknown key is an error" and parsing once. |
| C. One struct in its own small file, shared | **Yes.** |

**7. The three settings files**

| Option | Verdict |
|---|---|
| A. Folders: `arch.d/`, `config.d/` | Not here. Drover reads `arch.toml` too, at `turn done`. A config folder is a product feature no adopter asked for. |
| B. `gates.yml` as one workflow file a job | No. It renames the checks callers see, and a feature that moves a folder touches several jobs at once. |
| C. Shared, each under a size limit | **Yes.** |

**8. Files whose cause this ADR removes**

| Option | Verdict |
|---|---|
| A. Mark them shared so they leave the report now | No. Nothing in them is shared any more; a mark that means nothing hides the next one that does. |
| B. Leave them unmarked | **Yes.** They run out of the 14 days by themselves. |

## Decision

A release:

1. **The version is written once**, in `[workspace.package]`. The two path dependencies drop their `version` key.
2. **`Cargo.lock` is generated.** `scripts/gen.sh` starts with `cargo update --workspace --offline`.
3. **The docs name no current version.** The pin example reads `pin <version>`.

Docs:

4. **One page an area.** `README.md` keeps what it is, intent, non-goals and adoption, word for word, and names
   the folders. Its other six sections move, word for word, to `docs/commands.md`, `docs-gate.md`, `speed.md`,
   `local-gates.md`, `pinning.md` and `workflows.md`. The packs table is deleted. `README.md` is frozen.
5. **One file an upgrade note**: `docs/upgrading/v<version>.md`. The five notes move there.
6. **A merged record is frozen**: `docs/architecture/**`. A line may be reworded or removed. Anything new is a new
   file in the folder, or a new ADR.

The run's inputs:

7. **The model's `lib.rs` is a generated index**: `mod x; pub use x::*;` for each file beside it. What it holds
   today moves to `id.rs`, `config.rs`, `packs.rs` and `plan.rs`.
8. **A run carries the config whole.** `RunCtx.config` and `CheckCx.config` replace the six fields copied from
   it. `core/duplication` and `core/surface` read it there.
9. **What the environment says is one value.** `Facts` in the model, filled by `Facts::read` from a lookup the
   caller passes: the cli's reads the process, selftest's reads a case's `env` file.
10. **A check's context is built in one place**, `RunCtx::check`. `baseline::write` takes a `RunCtx`.
11. **A check that writes its own baseline exports the writer.** `scripts/gen.sh` adds `check::baseline` to
    `check/mod.rs`, with an arm for each check file that has one.
12. **A capability says whether it is CI only**: `Capability::ci_only` in the model. `plan.rs` asks it.

Tests:

13. **One test file an area.** The cli's `tests/check.rs` keeps the verb's own tests and is frozen. The rest move
    to `check_scope.rs`, `check_baseline.rs`, `check_kept.rs`, `check_deps.rs`, `check_tools.rs`, `check_off.rs`
    and `check_surface.rs`. Its `repo` and `gk` helpers and gate-file texts move to `tests/common`.
14. **A test builds a gate from a gate file's text, and counts what is there.** No `Gate` is written out field by
    field. `perf.rs` compares the report with the plan. The selftest test counts the fixture folder.

Marks:

15. **Nine files are shared, each under a size limit**: the eight in the table of `README.md`, and the model's
    new `config.rs`. The limits are in the last section.
16. **Three bans keep decisions 8 to 10**: no `config::load` in a check but `arch` and `pin`, no `env::var` in a
    verb, no `CheckCx` written out outside `run/cx.rs`.

Shapes: `shapes.md`. Who may call whom: `boundaries.md`.

## Consequences

- A release is two hand-edited lines (the version, and the pin in one ratchet fixture that must name the running
  version) and `just gen`. It still rides a feature's pull request; two that pick different versions still meet
  on one line of `Cargo.toml`.
- A config table opens the model's `config.rs` and the code that reads it. An environment value opens the
  model's `facts.rs` and the check that reads it. Neither opens `cx.rs`, `check.rs`, `cli.rs`, `selftest.rs` or
  `baseline.rs`.
- A new model file needs `just gen`. A name that two model files both export fails to compile where it is used.
- `rust/dead-code`'s list names files: the lines of deleted readers go, and `baseline rust/dead-code` shrinks it.
  A model type that only the old export list named would surface there: it becomes `pub(crate)` or goes.
- `README.md` cannot grow. A new area is a new page; the README does not list pages by name.
- A record cannot grow after merge. An answer the owner gives later is a new file beside it. Rewording sweeps
  stay possible; they are no longer counted, and nothing asks for them.
- `core/arch` now runs cargo before the wrapper's build: `gen.sh` needs the registry cache the build has
  already filled. A host that has never built runs `cargo fetch` once.
- `gates.yml` still spells a leg's steps twice, in `leg` and `leg-after`. That doubles a feature's lines there;
  it is not why the file is shared, and it is not changed.
- `run/gate.rs` is shared as it is. Its `gate` function is 54 of 60 lines: the next layer must make room first.
- `arch.toml` grows by about 60 lines, to about 235 of its 300.
- The other nine cli test files keep their own `gk`: each clears a different environment. Not this issue.
- Seven files stay on the next report by count alone (the README's table says which). The lane that report
  starts has nothing to do for them.
- Tests change where they read a context (`cx.facts.head`, `cx.config.integration`) and as decisions 13 and 14
  say. No assertion on behaviour changes. This is not a `--refactor` issue in drover's sense.
- `src/` shrinks: the two contexts lose 20 fields and their copies and gain 4; `Facts` and the moved files add
  about as much as `lib.rs`'s export lists remove.

## How the pull request proves it

```
just gen && git diff --exit-code                       # 0: the generator changes nothing it wrote
git diff --exit-code <base> -- skill/                  # 0: the built skill is the same bytes
./.gatekeeper/run check                                # 0: every gate, core/arch and core/docs included
./.gatekeeper/run selftest                             # 0: every fixture case as before
cargo test --workspace                                 # 0, with the same test names as on <base>
```

- A release, rehearsed and not committed: change the one version line, run `just gen`, and `git diff --stat`
  names `Cargo.toml` (1 line), `Cargo.lock` (3) and the built skill.
- The docs: the six pages and five notes, joined in the README's order, differ from lines 92 to 284 of the
  base's `README.md` only in headings, links, the pin example and the deleted packs section.
- `core/docs` may name a moved field of a watched file: the PR body then says `no doc: moved, no key changed`.

## Slices

One pull request for #174, on this branch. Each commit leaves the tree green and carries its own `arch.toml` lines.

| # | Commit | Decisions |
|---|---|---|
| 1 | The release: one version line, the lockfile generated | 1 to 3 |
| 2 | The docs: pages, upgrade notes, records frozen | 4 to 6 |
| 3 | The run's inputs: the model's index, config and facts, baseline writers, capabilities | 7 to 12, 16 |
| 4 | The tests: `check.rs` by area, counts from the folder | 13, 14 |
| 5 | The shared marks for the three settings files | 15 |

## The `.drover/arch.toml` lines

The three top-level keys become:

```toml
generated = ["crates/gatekeeper/src/cmd/mod.rs", "crates/gatekeeper-engine/src/check/mod.rs", "skill/gatekeeper/**", "Cargo.lock", "crates/gatekeeper-model/src/lib.rs"]
generate = "sh scripts/gen.sh"
frozen = ["crates/gatekeeper-engine/src/skill.rs", "README.md", "docs/architecture/**", "crates/gatekeeper/tests/check.rs"]
shared = ["crates/gatekeeper-engine/src/run.rs", "Cargo.toml", ".drover/arch.toml", ".gatekeeper/config.toml", ".github/workflows/gates.yml", "crates/gatekeeper-engine/src/plan.rs", "crates/gatekeeper-engine/src/run/gate.rs", "crates/gatekeeper-model/src/config.rs", "crates/gatekeeper-model/src/gate.rs", "crates/gatekeeper-model/src/report.rs"]
```

Four tables after the last `[[collect]]`. The test glob is `check_*.rs`, not `*.rs`: a frozen file that matched
its own folder's glob would be exempt.

```toml
[[collect]]
dir = "docs"
glob = "*.md"

[[collect]]
dir = "docs/upgrading"
glob = "*.md"

[[collect]]
dir = "crates/gatekeeper-model/src"
glob = "*.rs"

[[collect]]
dir = "crates/gatekeeper/tests"
glob = "check_*.rs"
```

Six tables after the existing `[[size]]` tables, which stay:

```toml
[[size]]
paths = ["Cargo.toml"]
max_file_lines = 40

[[size]]
paths = [".gatekeeper/config.toml", "crates/gatekeeper-model/src/config.rs"]
max_file_lines = 110

[[size]]
paths = ["crates/gatekeeper-engine/src/run/gate.rs"]
max_file_lines = 180

[[size]]
paths = [".drover/arch.toml", "crates/gatekeeper-engine/src/plan.rs", "crates/gatekeeper-model/src/report.rs"]
max_file_lines = 300

[[size]]
paths = ["crates/gatekeeper-model/src/gate.rs"]
max_file_lines = 320

[[size]]
paths = [".github/workflows/gates.yml"]
max_file_lines = 350
```

Three tables after the last `[[ban]]`:

```toml
[[ban]]
pattern = "config::load"
paths = ["crates/gatekeeper-engine/src/check/**"]
except = ["crates/gatekeeper-engine/src/check/arch.rs", "crates/gatekeeper-engine/src/check/pin.rs"]
reason = "a check reads the run's config from its context: the file is parsed once, at the edge"

[[ban]]
pattern = "env::var"
paths = ["crates/gatekeeper/src/cmd/**"]
reason = "cli.rs reads the environment once; a value a check needs is a field of Facts"

[[ban]]
pattern = "CheckCx {"
paths = ["crates/gatekeeper-engine/src/**"]
except = ["crates/gatekeeper-engine/src/run/cx.rs"]
reason = "RunCtx::check builds a check's context; a second place repeats every field"
```

`generate` does not change: `sh scripts/gen.sh` writes all five generated entries.
