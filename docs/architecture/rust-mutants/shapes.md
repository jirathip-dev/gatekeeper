# Shapes

## Repo config: `[rust.mutants]` (model `packs.rs`, beside `RustFuzz`)

```rust
/// `[rust.mutants]`: turns the weekly cargo-mutants recipe on; absent, `rust/mutants` is off.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RustMutants {
    pub paths: Vec<Glob>,                        // ≥ 1, else config.rs refuses
    #[serde(default = "forty_five_minutes")]
    pub cap_secs: Secs,                          // default Secs(2700), ≥ 1
}
// RustPack gains: pub mutants: Option<RustMutants>,
```

config.rs refuses an empty `paths` or `cap_secs = 0` with
`.gatekeeper/config.toml: [rust.mutants] names its paths, and cap_secs is at least 1`.

## Gate file: the `weekday` key (model `gate.rs`, `health.rs`)

```rust
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Weekday { Monday, Tuesday, Wednesday, Thursday, Friday, Saturday, Sunday }

impl Date { pub fn weekday(self) -> Weekday }   // 1970-01-01 was a Thursday; days.rem_euclid(7)

// GateFile: #[serde(default)] pub weekday: Option<Weekday>
// Gate:     pub weekday: Option<Weekday>
// refusal:  weekday with when = "always" → "`weekday` narrows a nightly gate: give it `when = \"nightly\"`"

// model plan.rs
pub enum Skip { …, NotItsDay(Weekday) }       // "a weekly gate: it runs on sunday (or name it with --gate)"
```

## `packs/rust/gates/mutants.toml`

```toml
about = "weekly, off until the repo's config has [rust.mutants]: cargo-mutants on its paths, capped at cap_secs (default 2700); a surviving mutant not in .gatekeeper/baseline/rust-mutants.txt is red, and a listed one tests now kill is red until its line goes"
fix = "a new survivor names code no test checks: add a test that fails under that mutant; a stale line goes from .gatekeeper/baseline/rust-mutants.txt (delete it, or ./.gatekeeper/run baseline rust/mutants); a missing tool is installed on the host by its owner with the command the log names, never by the gate"
budget_secs = 3600
when = "nightly"
weekday = "sunday"
setup = ["rust"]
rule = [ …setup, install command, list workflow: three lines, as fuzz's… ]

[[step]]
check = "mutants"
```

## The list: `.gatekeeper/baseline/rust-mutants.txt`

One key a line, sorted, no comments. This is the generic list format, read by `baseline.rs`.

```
crates/core/src/parse.rs: replace + with - in parse_len
crates/core/src/parse.rs: replace == with != in eat
crates/core/src/parse.rs: replace == with != in eat #2
crates/core/src/parse.rs: replace parse_len -> usize with 0
```

### The key

`missed.txt` line (cargo-mutants' mutant name): `crates/core/src/parse.rs:41:17: replace == with != in eat`

```rust
// check/mutants/key.rs, pure
pub(crate) struct Survivor { file: String, line: u32, col: u32, what: String }   // what = text after "L:C: "
pub(crate) fn parse(line: &str) -> Option<Survivor>                              // None for a line it cannot read
pub(crate) fn keys(survivors: Vec<Survivor>) -> Vec<String>
//   key = "{file}: {what}"; twins (same key) sorted by (line, col), the 2nd on get " #2", the 3rd " #3" …
```

The parse splits on the first `:<digits>:<digits>: ` after the path, so a path holding `:` still works. A line it
cannot read is a finding (`mutants.out/missed.txt: unreadable line: …`), never dropped.

## What the check reads of cargo-mutants

| Read | Meaning |
|---|---|
| `cargo mutants --version` → `cargo-mutants X.Y.Z` | must equal `PINNED` |
| exit 0 / 2 / 3 | complete: all caught / some missed / some timed out |
| exit 4 | the tests fail on the unmutated tree |
| killed at `cap_secs` | unfinished |
| other exit | broken: the last stderr line |
| `<scratch>/mutants.out/missed.txt` | the survivors, one name a line (written as the run goes) |
| `caught.txt`, `timeout.txt` lines | the count of mutants tested, for the cap message only |

## Findings (exact text; the fixtures' `expect` files quote them)

```
cargo-mutants is missing: the host's owner installs it with `cargo install cargo-mutants --locked --version <PINNED>`
cargo-mutants <found> is not the pinned <PINNED>: the host's owner installs it with `cargo install cargo-mutants --locked --version <PINNED>`
the tests fail without mutation: fix them before mutants can be judged
cap reached after <n> mutants in <cap_secs> s: narrow [rust.mutants] paths or raise cap_secs
cargo mutants exited <status>: <last stderr line>
<key>                                    (one per survivor; the generic list code drops listed ones)
stale: shrink the baseline (./.gatekeeper/run baseline rust/mutants): <key>      (run/gate.rs, as today)
```

`mutants::baseline` refuses with `rust/mutants: the run did not finish (<the finding>): nothing written`.

## Fixtures: `packs/rust/fixtures/mutants/`

The fake `_base/mutants-bin/cargo` answers `mutants --version` (`FAKE_VERSION`, default the pinned one) and
`FAKE_MISSING=cargo-mutants`. For a run, it copies the case's `fake/*.txt` into `<output>/mutants.out/` and exits
`FAKE_EXIT` (default 2 if `missed.txt` is non-empty, else 0). `FAKE_SLOW=1` makes it sleep past the cap.
`mutants/env` puts `mutants-bin` first on `PATH`.

| Case | Shows | File |
|---|---|---|
| `off` | no `[rust.mutants]`: nothing runs | `passes` |
| `no-new-survivors` | every survivor listed | `passes` |
| `line-shift` | the listed survivors reported at other lines: still matched | `passes` |
| `new-survivor` | one survivor not listed: its key | `expect` |
| `twins` | two same-text survivors in one function, one listed: `… #2` | `expect` |
| `shrunk-baseline` | a listed survivor now caught: the stale line | `expect` |
| `missing-tool` | the install command | `expect` |
| `wrong-version` | the pinned version and the install command | `expect` |
| `cap-reached` | `cap_secs = 2`, `FAKE_SLOW=1`: the cap finding, no stale line | `expect` |
| `tests-fail-unmutated` | exit 4 | `expect` |

`crates/gatekeeper/tests/check/check_mutants.rs` covers `baseline rust/mutants`: it writes all survivors when
there is no file, later drops a killed line and never adds a new one, and refuses after `cap-reached`.
