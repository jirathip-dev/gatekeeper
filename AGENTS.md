# AGENTS.md

gatekeeper is one pinned gate command (`.gatekeeper/run`) for every repo: core, Rust, Swift, TS and Supabase packs,
the same locally and in CI. It is not a build orchestrator (see README "Non-goals").

## Layout

- `crates/gatekeeper` CLI, `crates/gatekeeper-engine` runner, gates and arch checks, `crates/gatekeeper-model` types.
- `packs/` the gate packs (`packs/core/gates/` and so on); `.gatekeeper/` this repo's own config, baselines and
  local gates (`.gatekeeper/gates/`).
- `docs/` user docs (`docs/commands.md`, `docs/pinning.md`, `docs/upgrading/`); `docs/architecture/` design records.
- `skill/gatekeeper/` the shipped skill; `scripts/gen.sh` regenerates version-stamped fixtures (`just gen`).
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
- Format: `cargo fmt`. The full set (`just check`) is CI's job; lanes run targeted tests only.
- After touching CLI flags or config keys, run `just gen` and update `docs/` (the docs gate watches them).

## Rules and references

- `.drover/arch.toml` (frozen, generated, shared files and seams), `.drover/tiers.toml` (`daily` gates).
- `docs/docs-gate.md`: backticked paths in this file, `README.md`, `docs/` and `skill/` must exist.
- No new comments beyond `// SAFETY:`, `// TODO(#N)` and one `///` on a public item (`core/arch` fails them).
