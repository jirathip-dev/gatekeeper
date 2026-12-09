# gatekeeper

One pinned gate command for every repo, the same locally and in CI: core, Rust, Swift, TS and Supabase packs;
affected projects, shards and a result cache; signed releases, TestFlight and Supabase deploy workflows. Not a build
orchestrator.

## What it is

A pinned binary behind a short shell wrapper, `.gatekeeper/run`. A developer runs `./.gatekeeper/run check` locally,
`drover turn done` runs the same command as its done check, and CI runs it through the reusable `gates.yml`. The
wrapper reads the `[pin]` table, fetches that release's binary for the host, checks its sha256 and runs it. Nothing
is installed on the host or the runner. Every gate runs even after one fails, so one run shows every failure. Full
logs go to `target/gatekeeper/`.

## Intent

- One gate kit for every repo: the packs hold the lints, bans and checks that each repo used to copy.
- The same command everywhere: a lane, a laptop and CI run one binary at one version over one plan.
- Fix once: a gate fixed or tightened in gatekeeper reaches every repo with its next pin bump.
- Fast, with budgets: only the projects a change can reach, a result cache for passes, a wall-time budget per gate.

## Non-goals

- Not a build orchestrator like Nx or Turborepo. There is no task graph between targets.
- No build-output cache. The result cache records passes and restores no files; a gate that keeps files is never
  cached.
- No generators, no daemon or watch mode, no distributed execution.

## Adopt it

The wrapper, `.gatekeeper/run`, is the same bytes in every repo on one version: `./.gatekeeper/run pin <version>` writes it from the public GitLab project `guyjrt/gatekeeper`, at `https://gitlab.com/api/v4/projects/guyjrt%2Fgatekeeper/packages/generic/gatekeeper/<version>/<file>` (1.10.x and older: `guyjrt/gatekeeper-releases`; [docs/pinning.md](docs/pinning.md)).
Then `.gatekeeper/config.toml`:

```toml
packs = ["core", "rust"]          # core, rust, swift, ts, supabase
integration = "staging"           # the branch pull requests target

[pin]
version = "1.1.0"
x86_64-unknown-linux-gnu = "5cc4e98a0140ee0e190752bd141d74cf7790c943e7846078fbba4dddeaca85e4"
aarch64-apple-darwin = "61be2d06fb38d761348f289c4b5c8e1c43be4b346c3fc00f22b5019e2fa9d959"

[cache]                           # optional: turns the result cache on
recheck = 1
```

The `ts` pack needs a `[ts]` table (`projects`, `install`); the `swift` pack a `[swift]` table (`sources`, and
`packages` or `projects`). `core/deps` reads `.gatekeeper/deps.toml`: each direct dependency with its reason.

A gate that cannot pass at adoption, even with a baseline, is turned off alone in `[off]`, each with its reason;
the rest of its pack still runs:

```toml
[off]
"rust/clippy" = "pre-adoption pedantic findings; own issue"
"core/deps" = "dependency reasons not written yet; own issue"
```

`check`, `list` and the `gates / done` summary show each one as `off: <reason>`. An entry with an empty reason, a gate
no configured pack has, or `core/pin` is a config error.

`.github/workflows/ci.yml`, the whole file. The workflow is named by its commit; the tag is a comment:

```yaml
name: ci
on:
  push:
    branches: [main, staging]
  pull_request:
    types: [opened, synchronize, reopened, edited]

permissions:
  contents: read

jobs:
  gates:
    uses: jirathip-dev/gatekeeper/.github/workflows/gates.yml@c76c64fa790a1a5e5e608c25139960e74db8b44d # v1.1.0
    secrets:
      private-names: ${{ secrets.PRIVATE_NAMES }}
```

Each secret is passed by name; `core/pin` refuses `secrets: inherit`. Branch protection needs one check,
`gates / done`, whatever the packs. Freeze `ci.yml` so a CI-only step can never come back: in `.drover/arch.toml`,

```toml
frozen = [".github/workflows/ci.yml"]
```

Findings that predate adoption go in a baseline that only shrinks: `./.gatekeeper/run baseline ts/oxlint` writes
`.gatekeeper/baseline/<pack>-<gate>.txt`, here `ts-oxlint.txt`. A listed finding passes, a new one fails, and a fixed one must leave the list.

## Docs

- `docs/`: one page an area: the commands, the docs gate, speed, repo-local gates, pinning, the workflows.
- `docs/upgrading/`: one note for each release that asks something of a repo.
- `skill/gatekeeper/`: the lane skill, written by `./.gatekeeper/run skill --to <dir>`; `skill/gatekeeper/packs/`
  has every gate with its budget and fix.
- `docs/architecture/`: the design records. A record says what was decided then; it is not kept current.
