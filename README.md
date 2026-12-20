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

The wrapper, `.gatekeeper/run`, is the same bytes in every repo on one version: `./.gatekeeper/run pin <version>` writes it from the GitHub Release of the public mirror `jirathip-dev/gatekeeper`, at `https://github.com/jirathip-dev/gatekeeper/releases/download/v<version>/<file>` (1.12.x and older stay on GitLab; [docs/pinning.md](docs/pinning.md)).
Then `.gatekeeper/config.toml`:

```toml
packs = ["core", "rust"]          # core, rust, swift, ts, supabase
integration = "staging"           # the branch pull requests target

[pin]
version = "1.15.0"
x86_64-unknown-linux-gnu = "0c3e4b319c380b1040a3919752c93dbe2826221c82b6d22701998e7f7fe89fc4"
aarch64-apple-darwin = "206186c44e8645f6d61eb081f19c65ea4027fd099aed282ac05e5b2075ce2c44"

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

`check` and `list` show each one as `off: <reason>`. An entry with an empty reason, a gate no configured pack has, or
`core/pin` is a config error.

In CI, run `./.gatekeeper/run check --ci` (with `--pr <n>` or `--push <branch>` for the result cache, and `--nightly`
for `when = "nightly"` gates; [docs/commands.md](docs/commands.md), [docs/speed.md](docs/speed.md)). The reusable
`gates.yml` workflow was removed after v1.10.1.

Findings that predate adoption go in a baseline that only shrinks: `./.gatekeeper/run baseline ts/oxlint` writes
`.gatekeeper/baseline/<pack>-<gate>.txt`, here `ts-oxlint.txt`. A listed finding passes, a new one fails, and a fixed one must leave the list.

## Docs

- `docs/`: one page an area: the commands, the docs gate, speed, repo-local gates, pinning, releases.
- `docs/upgrading/`: one note for each release that asks something of a repo.
- `skill/gatekeeper/`: the lane skill, written by `./.gatekeeper/run skill --to <dir>`; `skill/gatekeeper/packs/`
  has every gate with its budget and fix.
- `docs/architecture/`: the design records. A record says what was decided then; it is not kept current.
