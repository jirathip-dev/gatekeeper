# Hotspots, week of 2026-11-30: the shapes (#174)

## The version, once

```toml
[workspace.package]
version = "1.9.0"
edition = "2024"
license = "MIT"
publish = false

[workspace.dependencies]
gatekeeper-model = { path = "crates/gatekeeper-model" }
gatekeeper-engine = { path = "crates/gatekeeper-engine" }
```

Nothing is published (`publish = false`), so a path dependency needs no version.

## What `scripts/gen.sh` writes, in order

| # | Writes | From | New |
|---|---|---|---|
| 1 | `Cargo.lock` | `cargo update --workspace --offline`: the workspace's own three entries, no other | yes |
| 2 | `crates/gatekeeper-model/src/lib.rs` | each `*.rs` beside it | yes |
| 3 | `crates/gatekeeper-engine/src/check/mod.rs` | each `*.rs` beside it; now also `baseline`, an arm for each file with a line starting `pub fn baseline(` | the arms |
| 4 | `crates/gatekeeper/src/cmd/mod.rs` | each `*.rs` beside it | no |
| 5 | `skill/gatekeeper/**` | `./.gatekeeper/run skill --to skill` | no |

Step 1 is first: the wrapper builds with `--locked`, so step 5 needs the lockfile right.

## The model's `lib.rs`, the whole file

```rust
mod cache;
mod config;
mod docs;
mod facts;
mod gate;
mod glob;
mod health;
mod id;
mod names;
mod packs;
mod plan;
mod ratchet;
mod report;
mod scope;
mod select;

pub use cache::*;
pub use config::*;
…one line a module, in the same order
```

Every public item of every model file is exported today, by name; the star exports the same 97 names and the
moved ones. An item a module wants to keep to the crate is `pub(crate)`.

| New file | Takes from `lib.rs` |
|---|---|
| `id.rs` | `PackId`, `GateId`, `is_name`, `Secs` |
| `config.rs` | `Config`, `Pin`, `CheckoutWord`, `ReleasePin` |
| `packs.rs` | `RustPack`, `TsPack`, `SwiftPack`, `XcodeProject` |
| `plan.rs` | `Filter`, `RepoRun`, `Plan`, `Job`, `job_label`, `artifact`, `Planned`, `Decision`, `Skip` |
| `facts.rs` | nothing: `Facts` is new |

## The config

```rust
/// `.gatekeeper/config.toml`, parsed once at the edge; an unknown key is an error.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    …the 16 fields of today, unchanged
}

impl Default for Pin {
    fn default() -> Pin {
        Pin::Checkout(CheckoutWord::Checkout)
    }
}
```

The default is a repo with no packs: what `RunCtx::lane` holds until a caller sets one, and what a fixture case
without a config file runs with. It is derived, so a new table is still one line.

## What the environment says

```rust
/// What a run reads from its environment by name: once, at the edge.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct Facts {
    /// `DROVER_PRIVATE_NAMES`, one name a line.
    pub names: Option<PrivateNames>,
    /// `GATEKEEPER_HEAD`: the PR's head sha.
    pub head: Option<String>,
    /// `GITHUB_HEAD_REF`: the PR's head branch.
    pub head_ref: Option<String>,
    /// `GATEKEEPER_TODAY`, else the day of `now`, in UTC.
    pub today: Date,
}

impl Facts {
    /// # Errors
    pub fn read(var: &dyn Fn(&str) -> Option<String>, now: SystemTime) -> Result<Facts, String>;

    /// Nothing set, on this day.
    pub fn on(today: Date) -> Facts;
}
```

- `read` never touches the process: the caller passes the lookup. A value that is empty after trimming is unset,
  as today; the names list is not trimmed.
- The four names are today's, read today by `cli::private_names`, `head`, `head_ref` and `today`, and a second
  time by selftest's `case_ctx`. Both readers are deleted.
- `host`, `job_start`, the event and `pushed_before` stay in `cli.rs`: they say which run this is, they need the
  event's payload or git, and no check reads them by name.

## The two contexts

```rust
#[non_exhaustive]
pub struct RunCtx {
    pub root: PathBuf,
    pub out: PathBuf,
    pub cache: PathBuf,
    /// The repo's config, whole.
    pub config: Config,
    /// What the environment says; a fixture case's from its `env`.
    pub facts: Facts,
    pub base: Option<String>,
    pub pushed: Option<String>,
    pub pr_body: Option<PathBuf>,
    pub after_reports: Option<PathBuf>,
    pub results: Option<Results>,
    pub timings: Option<PathBuf>,
    pub host: Host,
    pub platform: Platform,
    pub job_start: Option<SystemTime>,
    pub tools: BTreeMap<String, PathBuf>,
    pub env: Vec<(String, String)>,
}

pub struct CheckCx<'a> {
    pub root: &'a Path,
    pub scratch: &'a Path,
    pub cache: &'a Path,
    pub tools: &'a BTreeMap<String, PathBuf>,
    pub config: &'a Config,
    pub facts: &'a Facts,
    pub base: Option<&'a str>,
    pub pushed: Option<&'a str>,
    pub pr_body: Option<&'a Path>,
    pub note: &'a OnceCell<String>,
}
```

| Gone from both | Read as |
|---|---|
| `integration`, `rust`, `ts`, `swift`, `docs`, `tests` | `cx.config.integration`, `cx.config.rust`, … |
| `names`, `head`, `head_ref`, `today` | `cx.facts.names`, … |

`CheckCx::ts`, `swift` and `tool` stay. `CheckCx` is written out in one place, `RunCtx::check`.

## The baseline writers

```rust
// crates/gatekeeper-engine/src/check/mod.rs, generated, below `run`
pub fn baseline(name: &str, cx: &CheckCx) -> Option<Result<Written>> {
    match name {
        "arch" => Some(arch::baseline(cx)),
        "duplication" => Some(duplication::baseline(cx)),
        "surface" => Some(surface::baseline(cx)),
        "test-health" => Some(test_health::baseline(cx)),
        _ => None,
    }
}
```

`Written` stays in `baseline.rs`. What `baseline::ceilings` does for one or several ceiling files moves to
`ratchet/folder.rs`, where the two callers, `duplication` and `surface`, already write.

## The README's last section, the only new prose

```markdown
## Docs

- `docs/`: one page an area: the commands, the docs gate, speed, repo-local gates, pinning, the workflows.
- `docs/upgrading/`: one note for each release that asks something of a repo.
- `skill/gatekeeper/`: the lane skill, written by `./.gatekeeper/run skill --to <dir>`; `skill/gatekeeper/packs/`
  has every gate with its budget and fix.
- `docs/architecture/`: the design records. A record says what was decided then; it is not kept current.
```

A page starts with its old heading one level up (`# Commands`). An upgrade note is its paragraph under a heading
of its own first words (`# Upgrading to v1.8.0`).
