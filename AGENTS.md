# AGENTS.md

gatekeeper is one pinned gate command (`.gatekeeper/run`) for every repo: core, Rust, Swift, TS and Supabase packs,
the same locally and in CI. It is not a build orchestrator (see README "Non-goals").

## Layout

- `crates/gatekeeper` CLI, `crates/gatekeeper-engine` runner, gates and arch checks, `crates/gatekeeper-model` types.
- `packs/` the gate packs (`packs/core/gates/` and so on); `.gatekeeper/` this repo's own config, baselines and
  local gates (`.gatekeeper/gates/`).
- `docs/` user docs (`docs/commands.md`, `docs/pinning.md`, `docs/upgrading/`); `docs/architecture/` design records.
- `skill/gatekeeper/` the shipped skill; `scripts/gen.sh` regenerates version-stamped fixtures and the lists of files
  the binary embeds, `crates/gatekeeper-engine/src/embedded/` (`just gen`).
- `scripts/rustc.sh` (cargo's `rustc-wrapper` here): a library with no incremental state comes from the host's `sccache`,
  shared by every checkout, with the state of its last cached compile, so its first edit is incremental too. Sharing the
  state needs `-Zremap-cwd-prefix`, so `RUSTC_BOOTSTRAP` is set there; `-Zallow-features=` keeps unstable features off.
  A hit needs every dependency's bytes to be the same in each checkout, so the checkout's path is taken out of a crate
  with an `OUT_DIR`.
- `ci/` ratchet and CI tests.
- `crates/*/tests/proofs/` Kani proofs of private functions, each held by a `[law]` gate `.gatekeeper/gates/law-*.toml`:
  changing one needs the owner's decision. Run one with `./.gatekeeper/run check --gate local/law-glob`.
- `crates/gatekeeper-engine/tests/props/` proptest properties of private functions, for decisions and formats made of
  text, which Kani cannot search. A law holds `select.rs`, `findings.rs` and `plan.rs`: changing one needs the owner's
  decision. Names hold `prop` (`rust/proptest`).

## Check and test

- One gate: `./.gatekeeper/run check --gate core/docs` (`./.gatekeeper/run list` shows every gate and its budget).
- Targeted tests: `cargo nextest run -p <crate>`, or `cargo test -p <crate> --test <harness> <module>::`
  (harnesses: `model`, `engine`, `check`; `perf` is alone in its own).
- A test starts no process: it calls `gatekeeper::run` and the checks over a repo in memory (`gk` and `git` in
  `crates/gatekeeper/tests/check/support.rs`), with a Rust stand-in for each program a gate runs. The few that need
  the real git, `sh` or cargo say so by name (`real_gk`, `common::git`, `the_real_git_…`); `local/repo-alike` holds git
  and the repo in memory to the same answers. An engine unit test gets its folder, repo and stand-ins from
  `crates/gatekeeper-engine/src/testing/tests.rs`.
- Format: `cargo fmt`. The full set (`just check`) is CI's job; lanes run targeted tests only.
- After adding, moving or deleting a file in `packs/` or a skill topic, run `just gen`: the binary embeds the listed files.
- After touching CLI flags or config keys, run `just gen` and update `docs/` (the docs gate watches them).

## Rules and references

- `.drover/arch.toml` (frozen, generated, shared files and seams), `.drover/tiers.toml` (`daily` gates).
- `docs/docs-gate.md`: backticked paths in this file, `README.md`, `docs/` and `skill/` must exist.
- No new comments beyond `// SAFETY:`, `// TODO(#N)` and one `///` on a public item (`core/arch` fails them).
