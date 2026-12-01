# Hotspots, week of 2026-11-30 (#174)

## Summary

Decision: the 25 files are hot for six reasons, and each reason gets one fix. A release writes its version once.
The README becomes one page per area. Approved design records are frozen. A feature's settings reach its code
without passing through five shared files. Two lists that already have a folder are generated from it. Tests
stop repeating counts. Eight meeting-point files are marked shared under a size limit; one needs no change.
Slices: one pull request in five commits: release, docs, run inputs, tests, shared marks. No behaviour changes.
Open questions: one. The arch rules file can only become a folder if drover reads a folder: file that drover issue?

## Read in this order

| File | What |
|---|---|
| `usage.md` | how a release, a doc page, a new setting, a new environment value, a baseline writer and a test read afterwards |
| `adr.md` | the question, what the pull requests on each file did, the options, the 16 decisions, consequences, the proof, the `.drover/arch.toml` lines |
| `shapes.md` | `Facts`, the two contexts, the generated index and dispatch, the docs tree, what `scripts/gen.sh` writes |
| `boundaries.md` | which module may call which, where each moved piece goes, the life of a record |

## The 25 files

| # | File | Why it is hot | What it becomes | Class |
|---|---|---|---|---|
| 1 | `Cargo.lock` | a release rewrites three version lines by hand | written by `scripts/gen.sh` | generated |
| 2 | `Cargo.toml` | a release rewrites the version in three places | the version is written once | shared, 40 lines |
| 3 | `README.md` | the pin example's version, the upgrade notes, every area's reference | intent and adoption; one page an area under `docs/` | frozen |
| 4 | `crates/gatekeeper-model/src/lib.rs` | lists every module's names; holds the config's tables | an index of the folder, written by `scripts/gen.sh` | generated |
| 5 | `.drover/arch.toml` | every ADR appends its rules | the same file (open question) | shared, 300 lines |
| 6 | `crates/gatekeeper/src/cmd/check.rs` | one line per setting a check reads | sets the config and the facts once | cause removed |
| 7 | `crates/gatekeeper-engine/src/plan.rs` | names each CI-only capability; the skip rules | asks the capability; keeps the rules and their order | shared, 300 lines |
| 8 | `crates/gatekeeper-engine/src/selftest.rs` | one line per setting, one per environment value | hands the case's config and `env` over whole | cause removed |
| 9 | `crates/gatekeeper/tests/check.rs` | every feature appends its tests at the end | one test file an area; this one keeps the verb's own | frozen |
| 10 | `crates/gatekeeper-engine/tests/selftest.rs` | writes a gate out field by field; repeats fixture counts | builds a gate from a gate file's text; counts the folder | cause removed |
| 11 | `crates/gatekeeper-model/src/report.rs` | each reporting feature adds a field | unchanged: the report's one owner | shared, 300 lines |
| 12 | `docs/architecture/checks-to-gatekeeper/shapes.md` | sweeps rewrote an approved record | a record is frozen once merged | frozen |
| 13 | `.gatekeeper/config.toml` | each adopted feature adds its table | the same file | shared, 110 lines |
| 14 | `.github/workflows/gates.yml` | each feature that moves a folder in CI adds steps | the same file | shared, 350 lines |
| 15 | `crates/gatekeeper-engine/src/run/cx.rs` | every setting and environment value is named four times | the config whole, the facts whole | cause removed |
| 16 | `crates/gatekeeper-engine/src/run/gate.rs` | each layer after a gate's steps | unchanged: where those layers meet | shared, 180 lines |
| 17 | `crates/gatekeeper-engine/tests/perf.rs` | the number of gates, as a literal, twice | compares with the plan's own count | cause removed |
| 18 | `crates/gatekeeper-engine/src/baseline.rs` | names each check that writes its own baseline | each such check exports its writer; the dispatch is generated | cause removed |
| 19 | `crates/gatekeeper-engine/src/select/mod.rs` | its own feature, built in four slices | unchanged; one line since | none |
| 20 | `crates/gatekeeper-model/src/gate.rs` | each gate-file key | the gate file's one owner; says which capability is CI only | shared, 320 lines |
| 21 | `crates/gatekeeper/src/cli.rs` | one reader per environment value | one call reads them all | cause removed |
| 22 | `docs/architecture/checks-to-gatekeeper/adr.md` | as 12 | as 12 | frozen |
| 23 | `docs/architecture/gatekeeper/adr.md` | as 12 | as 12 | frozen |
| 24 | `docs/architecture/gatekeeper/usage.md` | as 12 | as 12 | frozen |
| 25 | `docs/architecture/test-health/adr.md` | as 12 | as 12 | frozen |

Generated, frozen and shared files leave the report when the pull request merges. The seven marked "cause removed"
hold no list any more, so no mark fits them: they stay on the report by count until the old pull requests leave
its 14 days, by 2026-12-14 at the latest. Number 19 leaves on 2026-12-06.

## The layout on one screen

```
 today                                            after
 ─────                                            ─────
 a release: Cargo.toml x3, Cargo.lock x3,         Cargo.toml, one line; `just gen` writes Cargo.lock
   README's pin example                           the docs name no current version

 README.md  291 lines                             README.md          frozen: what it is, intent, non-goals, adopt it
   commands, the docs gate, speed, local     ──▶  docs/<area>.md     six pages, the same words
   gates, pinning, workflows
   five upgrade notes                        ──▶  docs/upgrading/v<version>.md
   the packs table (lists 20 of 28 gates)    ──▶  deleted: skill/gatekeeper/packs/ is generated and complete

 model/src/lib.rs  369 of 400 lines               lib.rs             generated: `mod x; pub use x::*;` per file
   ids, the config, the plan's types         ──▶  id.rs · config.rs · packs.rs · plan.rs

 one setting a check reads: 8 places, 5 files     the model's config.rs, one line
 one environment value:     8 places, 5 files     the model's facts.rs, one field and one line
   RunCtx 24 fields, CheckCx 18              ──▶  16 and 10: `config`, `facts`, and what the verb was given

 baseline.rs names arch, test-health,             check/<name>.rs exports `baseline`; check/mod.rs (generated)
   duplication, surface                      ──▶  dispatches

 tests/check.rs  728 lines                        check.rs frozen: the verb; scope, baseline, kept, deps, tools,
                                             ──▶  off, surface each in their own file
```

## What it never does

- Change a verb, a flag, a config key, a row, a log, `report.json` or a workflow's jobs and check names.
- Change a word of a moved doc section, beyond the pin example's version and links.
- Add a dependency or a generator. Two more files become generated, by the script the repo already has.
- Edit an approved record.
