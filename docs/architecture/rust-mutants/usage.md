# Usage, sketched first

## A repo's setup PR

```toml
# .gatekeeper/config.toml
[pin]
version = "1.13.0"            # the release that ships rust/mutants (moved in this PR)

[rust.mutants]
paths = ["crates/core/src/**/*.rs", "crates/engine/src/plan.rs"]
# cap_secs = 2700             # optional; over the gate's 3600 s budget needs [budgets] "rust/mutants"
```

```sh
# the host's owner, once, through a run card (the gate never installs it):
cargo install cargo-mutants --locked --version <PINNED>

# the setup lane writes today's survivors (one capped run on the host):
./.gatekeeper/run baseline rust/mutants
#   wrote .gatekeeper/baseline/rust-mutants.txt: 14 lines
git add .gatekeeper/baseline/rust-mutants.txt   # core/ratchet allows it: the pin moved in this PR
```

```toml
# .drover/tiers.toml (drover repos): the sweep runs it; the plan picks the day
daily = ["rust/mutants"]
```

## A Monday nightly

```
$ ./.gatekeeper/run check --ci --nightly
  rust/mutants   skipped   a weekly gate: it runs on sunday (or name it with --gate)
```

## A Sunday nightly, a new survivor

```
$ ./.gatekeeper/run check --ci --nightly
  rust/mutants   FAIL   41m12s
    crates/core/src/parse.rs: replace < with <= in eat
  fix: a new survivor names code no test checks: add a test that fails under that mutant; …
```

## A Sunday nightly, a survivor now killed

```
  rust/mutants   FAIL
    stale: shrink the baseline (./.gatekeeper/run baseline rust/mutants): crates/core/src/parse.rs: replace parse_len -> usize with 0
```

The cleanup lane deletes that line (a shrink, so `core/ratchet` passes) and the next Sunday is green.

## The owner runs it now, on a Wednesday

```sh
./.gatekeeper/run check --nightly --gate rust/mutants
```

## Missing tool, cap reached

```
  rust/mutants   FAIL
    cargo-mutants is missing: the host's owner installs it with `cargo install cargo-mutants --locked --version <PINNED>`

  rust/mutants   FAIL
    cap reached after 212 mutants in 2700 s: narrow [rust.mutants] paths or raise cap_secs
```

## How the check reads (engine)

```rust
/// `[rust.mutants]` on: cargo-mutants on its paths, killed at `cap_secs`; each survivor is one key for the gate's list.
pub fn run(cx: &Cx) -> Result<Vec<String>> {
    let Some(m) = &cx.config.rust.mutants else {
        cx.note.set("off: no [rust.mutants] in .gatekeeper/config.toml".into()).ok();
        return Ok(Vec::new());
    };
    if let Some(wrong) = probe(cx) {
        return Ok(vec![wrong]);
    }
    match mutate(cx, m)? {
        Ran::Complete(missed) => key::keys_of(&missed),
        Ran::Unfinished(finding, missed) => Ok(once(finding).chain(key::keys_of(&missed)?).collect()),
    }
}

pub fn baseline(cx: &Cx) -> Result<Written> {
    let Some(m) = &cx.config.rust.mutants else { return Err(off()) };
    if let Some(wrong) = probe(cx) { return Err(refused(&wrong)) }
    match mutate(cx, m)? {
        Ran::Complete(missed) => crate::baseline::shrink(cx.root, &ID, key::keys_of(&missed)?),
        Ran::Unfinished(finding, _) => Err(refused(&finding)),
    }
}
```

`baseline::shrink` is the old ∩ now write that `baseline::write` already does inline. Impl moves that write into
a `pub(crate) fn` they both call, so the "only shrinks" rule exists once.
