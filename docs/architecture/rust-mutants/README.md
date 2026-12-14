# rust/mutants: a weekly cargo-mutants recipe with a survivor list that only shrinks (#340)

## Summary

Decision: a new `rust/mutants` gate, off until a repo writes `[rust.mutants]` with its paths. It runs in the nightly run on Sundays only, stops at a 45-minute cap (the repo can change it), and keeps today's surviving mutants in a list that may only shrink. A survivor not on the list fails the gate. A survivor that tests now kill also fails, until the line is dropped from the list. The gate installs nothing: if cargo-mutants is missing or at another version, it fails with the exact install command.
Slices: (1) a nightly gate can be limited to one weekday; (2) the mutants check, its list and its fixtures; (3) the setup rules and docs. All three go in one PR.
Open questions: none. Approving this ADR is the owner decision behind the PR's `Ratchet:` line for the skill surface ceiling (see `adr.md`, Consequences).

## Read in this order

| File | What |
|---|---|
| `usage.md` | how it reads: a repo's setup PR, a Sunday run, a new survivor, a killed one, a missing tool, the check's code |
| `adr.md` | the question, what the code says, the options for cadence, list key, cap and list handling, the decision, consequences, slices, the `arch.toml` lines |
| `shapes.md` | the config table, the gate file, the list line and its key, cargo-mutants' outputs read, the findings' text, the fixtures |
| `boundaries.md` | where the code goes, who may call whom, two statecharts: the plan's weekday decision and one run of the check |

Read on gatekeeper staging 7c85756 (1.12.0, with #338 proptest and #339 fuzz merged), 2026-12-14.
cargo-mutants is not installed on this host. Its flags, output files and exit codes below come from its
documentation. The impl lane checks them against the release it pins, and the fake `cargo` in the fixtures
locks them down.

## The design on one screen

```
 .gatekeeper/config.toml            packs/rust/gates/mutants.toml           .gatekeeper/baseline/rust-mutants.txt
 [rust.mutants]                     when = "nightly"                        crates/core/src/parse.rs: replace + with - in parse_len
 paths = ["crates/core/src/**"]     weekday = "sunday"   ◀── new key        crates/core/src/parse.rs: replace parse_len -> usize with 0
 cap_secs = 2700   (optional)       [[step]] check = "mutants"              crates/core/src/parse.rs: replace == with != in eat #2
                                                  │
 check --nightly, today Sunday ──▶ plan runs it   │   other days: skipped "a weekly gate: it runs on sunday"
                                                  ▼
   cargo mutants --version == pinned?  no ─▶ red: install with `cargo install cargo-mutants --locked --version V`
   cargo mutants --no-shuffle --output <scratch> --file <each path>   killed at cap_secs
   exit 4 (tests fail unmutated) ─▶ red     killed at cap ─▶ red "cap reached after N mutants"
   missed.txt ─▶ keys (line:col dropped, #n for twins) ─▶ the generic baseline:
       key not listed  ─▶ red (a new survivor)
       listed, not met ─▶ red "stale: shrink the baseline" (killed or gone): delete the line, or `baseline rust/mutants`
   core/ratchet (every PR): the list only shrinks, unless the pin moved or a `Ratchet:` trailer
```
