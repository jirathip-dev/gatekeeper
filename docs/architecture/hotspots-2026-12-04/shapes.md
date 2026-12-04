# Hotspots, the report of 2026-12-04: the shapes (#301)

## The ratchet case's config, the whole file

`packs/core/fixtures/ratchet/list-grew-with-pin-moved/.gatekeeper/config.toml`, as the generator writes it. Only
`<version>` varies; the two digests are 64 zeros, as today.

```toml
packs = ["core"]
integration = "main"

[pin]
version = "<version>"
aarch64-apple-darwin = "0000000000000000000000000000000000000000000000000000000000000000"
x86_64-unknown-linux-gnu = "0000000000000000000000000000000000000000000000000000000000000000"
```

`<version>` is the `version` of `[workspace.package]` in `Cargo.toml`, read by the expression the release
already uses (`ci.yml`'s `version` job today, `scripts/release.sh` once #300 has merged):

```sh
sed -n '/^\[workspace.package\]/,/^\[/s/^version = "\(.*\)"/\1/p' Cargo.toml
```

The file is written whole, not patched: no part of a generated file is kept by hand.

## What `scripts/gen.sh` writes, in order

| # | Writes | From | New |
|---|---|---|---|
| 1 | `Cargo.lock` | `Cargo.toml` | |
| 2 | the ratchet case's `config.toml` | the workspace version | yes |
| 3 | the model's `lib.rs`, the cli's `tests/check/main.rs`, `check/mod.rs`, `cmd/mod.rs` | the files beside each | |
| 4 | `skill/gatekeeper/**` | the binary, built with the packs inside it | |

Step 2 comes before step 4: the binary embeds `packs/`, and the skill's `examples/core-ratchet.md` quotes the case.
A second run changes nothing.

## The marks

`generated`, one more entry:

| File | Written by |
|---|---|
| the ratchet case's `config.toml` | `sh scripts/gen.sh` |

`shared`, three more entries, each under a `[[size]]` table:

| File | Lines today | Limit | Why it is shared |
|---|---|---|---|
| `crates/gatekeeper-engine/src/run/cx.rs` | 166 | 200 | `RunCtx` and `CheckCx`: the ban on `CheckCx {` elsewhere |
| `crates/gatekeeper/src/cli.rs` | 257 | 300 | the environment's readers: the bans on `env::var` elsewhere |
| `crates/gatekeeper-engine/src/health/timed.rs` | 235 | 300 | test health's processes: the ban on `runner::` in `health/` |

No mark, because an open issue deletes the file or the part that was written into:

| File | Lines today | Goes with | What is left |
|---|---|---|---|
| `.github/workflows/ci.yml` | 69 | #300 | nothing |
| `crates/gatekeeper-engine/src/ci.rs` | 262 | #305, after #300 | by today's callers `secs` and `cache_line`, about 20 lines; where they live is #305's to decide |

The exact lines are at the end of `adr.md`.
