# ADR: rust/mutants, a weekly cargo-mutants recipe (#340)

## Summary

Decision: a new `rust/mutants` gate, off until a repo writes `[rust.mutants]` with its paths. It runs in the nightly run on Sundays only, stops at a 45-minute cap (the repo can change it), and keeps today's surviving mutants in a list that may only shrink. A survivor not on the list fails the gate. A survivor that tests now kill also fails, until the line is dropped from the list. The gate installs nothing: if cargo-mutants is missing or at another version, it fails with the exact install command.
Slices: (1) a nightly gate can be limited to one weekday; (2) the mutants check, its list and its fixtures; (3) the setup rules and docs. All three go in one PR.
Open questions: none. Approving this ADR is the owner decision behind the PR's `Ratchet:` line for the skill surface ceiling (see Consequences).

## Question

How does a Rust repo run cargo-mutants on paths it names, once a week, within a fixed cap, with a committed list of
surviving mutants that may only shrink? The list's key must stay the same when lines shift. The owner's budget rule
applies: nothing runs at the PR or fast tier, results are deterministic, and the gate installs no host tool.

## What the code says (staging 7c85756)

- `When` (model `health.rs`) has two values: `always` and `nightly`. `plan::decide` skips a nightly gate in a
  plain run and an always gate in a `--nightly` run. The filter reuses the same `When` for the kind of run.
- `rust/fuzz` (#339) is the closest relative. It is a built-in check (`check/fuzz.rs`), turned on by
  `[rust.fuzz]`, and it reads `cx.facts.today` to pick one target a night. A missing tool is a finding that names
  its install command. Fixtures run a fake `cargo` from `packs/rust/fixtures/_base/fuzz-bin/`.
  `GATEKEEPER_TODAY` fixes the date.
- `baseline.rs` and `run/gate.rs` handle every check's list the same way. The file is
  `.gatekeeper/baseline/<pack>-<gate>.txt`, one finding per line, matched exactly. A finding that is not listed
  fails the step. Only if every step passes, a listed line that no finding met fails as
  `stale: shrink the baseline (./.gatekeeper/run baseline <gate>)`. `baseline <gate>` writes old ∩ now (all of
  now when there is no file), unless the check exports its own `pub fn baseline` (`scripts/gen.sh` picks that up
  for the generated `check/mod.rs`).
- `core/ratchet` fails a PR that adds a line to any `.gatekeeper/baseline/*.txt`, unless the `[pin]` moved or a
  commit carries `Ratchet: <list> <old> → <new> (#issue, q<N>)`.
- The run's deadline is `budget_secs × 5` for the whole gate. `runner::capture_with` has no deadline, and
  `runner::shell` has one but logs instead of capturing.

## Options

### Cadence

| Option | For | Against |
|---|---|---|
| A. `When::Weekly`, a third value | one word in the gate file | `When` is also the run's kind, and a `--weekly` run means nothing. Every `match` on `When` has to handle it |
| **B. `when = "nightly"` plus a gate-file `weekday`; the plan skips it on other days** | the cadence stays two-valued, and the day only narrows it. The report says why it skipped. A gate named with `--gate` can run any day. No cache question, because a skipped gate never runs | a model field and a skip reason (about 15 lines) |
| C. The check returns early unless today is Sunday (fuzz style) | no model change | it reports a green pass on six days that never ran. A cache could record that pass for a tree and replay it on Sunday |
| D. Nightly, with 1/7 of the mutants each night (`--shard k/7` by date) | spreads the cost | this is not what was asked. A survivor shows up only on its shard's night, and seven nightly runs must all happen to cover a week |

### The list's match key

| Option | Against |
|---|---|
| cargo-mutants' name as it is (`file:line:col: replace + with - in f`) | any edit above the mutant changes the line, so every list line goes stale and every survivor looks new |
| A hash of the mutated source text | unreadable in a diff, and it moves when the body is formatted |
| **The name with `:line:col` dropped, plus `#n` for twins** | readable, and it survives line shifts. It moves only when the function is renamed or the file moves, and then the survivor really is a different place |

Twins are mutants in one function with the same text, like two `replace == with !=` in `eat`. They get `#2`,
`#3`… in source order, and the first has no suffix. If a new twin is added above an old one, the numbers move and
one key looks new. That is still a real new survivor, because the count grew.

### The cap

cargo-mutants has a timeout per mutant but no limit on the whole run. So the check starts it with a deadline of
`cap_secs` and kills it there. What happens with an unfinished run?

| Option | Against |
|---|---|
| Judge the mutants it tested and say nothing of the rest | not deterministic: a slower host tests fewer. A listed mutant it never reached looks killed, so `baseline` would drop it |
| **Red: `cap reached after N mutants: narrow [rust.mutants] paths or raise cap_secs`. The survivors found so far are still reported, and the stale check and `baseline` do not run** | a repo whose paths do not fit the cap is red until it narrows them. That is the honest outcome under "fixed caps" |

### Which list code

The generic list code already gives "new is red" and "killed is red until dropped". It reads the stale lines
only after every step passed, and a capped or broken run always has a red finding. So stale lines are judged only
after a complete run. The one gap is `baseline rust/mutants` on a capped run: the generic writer would keep only
the survivors it reached, and on a first write it would list the "cap reached" line itself. So the check exports
its own `pub fn baseline`. It refuses when the run was not complete, and otherwise writes old ∩ survivors (all
survivors when there is no file). It does that through `baseline::shrink`, the old ∩ now write moved out of
`baseline::write` so that both call it, and the rule lives in one place. `run/gate.rs` does not change.

## Decision

1. **Gate `rust/mutants`** (`packs/rust/gates/mutants.toml`) with `when = "nightly"`, `weekday = "sunday"`, one
   step `check = "mutants"`, `budget_secs = 3600` and `setup = ["rust"]`. It is off unless `[rust.mutants]` is
   present: then the check notes `off: no [rust.mutants]` and returns nothing, the way fuzz does.
2. **The weekday key** (slice 1). It is an optional field on any gate file, and it needs `when = "nightly"`. In a
   `--nightly` run, the plan skips the gate as `Skip::NotItsDay(day)` ("a weekly gate: it runs on sunday")
   unless `facts.today` falls on that day or the run names the gate with `--gate`. Days are counted in UTC from
   `Facts.today`, so `GATEKEEPER_TODAY` fixes them in tests. Sunday is the pack's choice, and a repo does not
   change it.
3. **Config `[rust.mutants]`**: `paths` (globs relative to the repo root, at least one, each passed as
   `--file`) and `cap_secs` (default 2700, at least 1). A cap over the gate's budget needs
   `[budgets] "rust/mutants"`, as fuzz's does.
4. **The tool**: a host install, never fetched or installed by the gate. The check pins one cargo-mutants version
   (`PINNED`, the latest release when impl builds it). If it is missing or at another version, the finding is
   `cargo-mutants <found|is missing>: the host's owner installs it with
   \`cargo install cargo-mutants --locked --version <PINNED>\``. The version is pinned because mutant names come
   from the tool, so a new version may rename them and break the list.
5. **The run**: `cargo mutants --no-shuffle --output <scratch> --file <p>…` at the repo root, killed at
   `cap_secs`. Exit 0 (all caught) and exit 2 or 3 (missed or timeouts) are complete runs. Exit 4 means the
   tests fail before any mutation, and that is red: `the tests fail without mutation: fix them first`. Being
   killed at the cap is red, as above. Any other exit is red with the log's last line.
6. **Outcomes**: the lines of `missed.txt` are the survivors. Caught and timed-out mutants count as killed
   (cargo-mutants' own rule), and unviable ones are ignored. Each finding is one key, and the generic list code
   judges it.
7. **The list**: `.gatekeeper/baseline/rust-mutants.txt`, one key a line, sorted. `mutants::baseline` writes it
   and refuses after an unfinished run. `core/ratchet` keeps it from growing.

## Consequences

- A repo turns it on with one PR: `[rust.mutants]`, the pin bump to the release that ships it, and the first list
  from `./.gatekeeper/run baseline rust/mutants` run on the host. The pin moves in that same PR, so `core/ratchet`
  accepts the new list without a trailer. If the list lands in a later PR, that PR needs a `Ratchet:` trailer.
- From then on, a Sunday nightly with a new survivor is red and names it. A survivor that tests now kill is red
  until its line is deleted. Deleting it by hand is fine, and so is a 45-minute `baseline` run. drover's cleanup
  sweep files either as an issue.
- A local fleet's sweep only runs when the integration head moved. If nothing merged on a Sunday, that week has no
  mutants run. The code did not change either, so nothing is lost until the next Sunday with a merge.
- `drover`'s `.drover/tiers.toml` lists `rust/mutants` as a `daily` gate in the adopting repo. The plan
  decides the day, so `turn done` and the PR tier never run it.
- The skill gains one gate page and the rust pack page gains its rules. The `surface-skill` ceiling rises (fuzz
  did the same, 316 → 326). The PR carries `Ratchet: surface-skill <old> → <new> (#340, q<this ADR's approval>)`.
- No release in this PR: #338, #339 and #340 ship together, cut by their own release issue.

## Slices (one PR, in this order of commits)

1. **Weekday**: `Weekday` and `Date::weekday` in the model, the `weekday` gate-file field and its check
   (it needs `when = "nightly"`), `Skip::NotItsDay`, and the rule in `plan::decide` that waives the day for
   `--gate`. Plan tests: skipped on Monday, run on Sunday, run on Monday with `--gate`, skipped in a PR run.
2. **Check**: `[rust.mutants]` in `model/packs.rs` and its checks in `config.rs`. `check/mutants.rs` (runs the
   tool, judges the exit, exports `run` and `baseline`), `baseline::shrink` moved out of `baseline::write` and `check/mutants/key.rs` (pure: the lines of
   `missed.txt` in, keys out). The runner's capture gets a deadline. The fake `cargo`, the fixtures, and
   `tests/check/check_mutants.rs` for `baseline`. Then `sh scripts/gen.sh` regenerates `check/mod.rs` and the
   skill.
3. **Docs**: the gate file's `about`, `fix` and `rule` lines (setup, the install command, the list workflow)
   render into `skill/gatekeeper/packs/rust.md` and `examples/rust-mutants.md` through `gen.sh`. No hand edits
   to generated files.

## `.drover/arch.toml` lines

No hot file to convert. The new check, gate, fixtures and test go into folders that are already collected
(`check/*.rs`, `packs/*/gates/*.toml`, `packs/*/fixtures/**`, `tests/check/check_*.rs`), and `check/mod.rs` and
`skill/gatekeeper/**` are already `generated`. Impl adds the pure-key ban:

```toml
[[ban]]
pattern = "runner::"
paths = ["crates/gatekeeper-engine/src/check/mutants/**"]
reason = "the survivor keys are pure: cargo-mutants' lines in, keys out; check/mutants.rs runs the tool"

[[ban]]
pattern = "fs::"
paths = ["crates/gatekeeper-engine/src/check/mutants/**"]
reason = "the survivor keys are pure: cargo-mutants' lines in, keys out; check/mutants.rs reads its files"
```
