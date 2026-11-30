# Hotspots, week of 2026-11-30: how the callers read (#174)

Read this first. These are the edits and call sites once the pull request lands; `adr.md` says why, `shapes.md` has
the types. The feature names in the examples (`retries`, `GATEKEEPER_ACTOR`, `licenses`) are made up.

## A pull request releases a version

```
 [workspace.package]
-version = "1.9.0"
+version = "1.10.0"
```

```
$ just gen                               # writes Cargo.lock, then the built skill, which names the version
$ git add Cargo.toml Cargo.lock skill/
```

- `Cargo.lock` is never edited or merged by hand. After a conflict, or a bump, run `just gen`.
- No doc names the current version, so no doc changes. The pin example reads `./.gatekeeper/run pin <version>`.
- One fixture still names it: the ratchet case whose `[pin]` must be the running version. That line is bumped by
  hand, as today.

## A pull request documents its area

```
README.md                  frozen: what it is, intent, non-goals, adopt it, where the docs are
docs/
  commands.md              today's "Commands", word for word
  docs-gate.md             "The docs gate"
  speed.md                 "Speed": affected projects, legs and shards, the result cache, budgets
  local-gates.md           "Repo-local gates"
  pinning.md               "Versioning and pinning", without the upgrade notes
  workflows.md             "Workflows"
  upgrading/
    v1.8.0.md              one note a release that asks something of a repo; five today
    v1.10.0.md             new: this pull request's own file
  architecture/            the records
```

- A feature edits its area's page. A new area is a new page. A release that asks something of an adopter adds
  `docs/upgrading/v<version>.md`; no other release adds a doc.
- `README.md` names the folders, never a page: a line there may be reworded, none added.
- Which gates a pack has, with budgets and fixes, is read in `skill/gatekeeper/packs/`, which `just gen` writes.
  There is no hand-kept table.

## A feature adds a config table

It defines the table's type in its own model file and names it once, in the model's `config.rs`:

```rust
pub struct Config {
    …
    #[serde(default)]
    pub surface: SurfaceConfig,
    #[serde(default)]
    pub retries: RetriesConfig,
}
```

Its check reads it from the context. Nothing else is opened:

```rust
pub fn run(cx: &Cx) -> Result<Vec<String>> {
    let max = cx.config.retries.max;
    …
}
```

Today the same table is also a field of `RunCtx` and of `CheckCx`, a line in `RunCtx::check`, in `RunCtx::lane`,
in `check`'s `prepare`, in selftest's `configured` and in `baseline`'s `with_cx`.

## A check reads something the environment says

One field and one line, both in the model's `facts.rs`:

```rust
pub struct Facts {
    …
    /// `GATEKEEPER_ACTOR`: who started the run.
    pub actor: Option<String>,
}

// in Facts::read
actor: given("GATEKEEPER_ACTOR"),
```

```rust
let Some(actor) = cx.facts.actor.as_deref() else { … };
```

A fixture case sets it in its `env` file, as today: selftest hands that file to `Facts::read`.

## `check` builds the run

```rust
let plan = plan::repo(&config, root, &|_| host, &filter)?;
let (mode, results) = cli::results(&config, args, root)?;
let mut cx = RunCtx::lane(root, &cli::cache());
cx.facts = cli::facts()?;
cx.base = base;
cx.pushed = cli::pushed_before().and_then(|b| run::pushed_base(root, &b));
cx.pr_body = args.value("--pr-body").map(PathBuf::from);
cx.after_reports = args.value("--after-reports").map(PathBuf::from);
cx.timings = args.value("--timings").map(PathBuf::from);
cx.results = results;
cx.host = host;
cx.job_start = cli::job_start();
cx.tools = config::tools(&config, root);
cx.config = config;
```

Every line left is something the verb was given: a flag, the host, the event. `cli::facts` is one line:

```rust
pub fn facts() -> Result<Facts, Error> {
    Facts::read(&|name| env::var(name).ok(), SystemTime::now()).map_err(Error)
}
```

## Selftest builds a case's run

```rust
let case_env = env(&prefixes);
let set = |name: &str| Some(typed(&case_env, name).to_owned()).filter(|v| !v.is_empty());
let given = |name: &str| match name {
    "DROVER_PRIVATE_NAMES" => names.clone().or_else(|| set(name)),
    "GATEKEEPER_HEAD" => set(name).or_else(|| Some(head.clone())),
    _ => set(name),
};
let mut cx = RunCtx::lane(&dir, &bench.cache);
cx.facts = Facts::read(&given, SystemTime::now()).map_err(Error)?;
cx.config = config.unwrap_or_default();
cx.base = Some(base);
cx.pr_body = pr_body;
cx.env = case_env;
cx.tools = bench.tools.clone();
cx.platform = bench.platform;
```

The two things a case says in its own way stay here: its `names` file, and its commit as the head when the
`env` file names none.

## A check keeps its own kind of baseline

Most checks list findings, and `baseline <gate>` writes that list. A check that keeps something else (a ceiling
file, the arch baseline) exports the writer beside `run`:

```rust
// crates/gatekeeper-engine/src/check/licenses.rs
pub fn run(cx: &Cx) -> Result<Vec<String>> { … }

pub fn baseline(cx: &Cx) -> Result<Written> { … }
```

`just gen` sees the function and adds the arm to `check/mod.rs`. `baseline.rs` names no check:

```rust
pub fn write(gate: &Gate, cx: &RunCtx) -> Result<Written> {
    let checks = check_steps(gate);
    let scratch = run::out_dir(&cx.root).join("check");
    if let [name] = checks[..]
        && let Some(written) = check::baseline(name, &cx.check(&scratch.join(name), &OnceCell::new()))
    {
        return written;
    }
    …the list of findings, or a timed gate's slow tests, as today
}
```

The `baseline` verb builds its `RunCtx` as `check` does, with the config and the facts.

## A gate needs something only CI has

One arm in the model, beside the capability; `plan.rs` is not opened:

```rust
impl Capability {
    pub fn ci_only(self) -> bool {
        match self {
            Capability::Containers | Capability::Coverage | Capability::QuietHost => true,
            Capability::PrivateNames => false,
        }
    }
}
```

## A feature tests `check`

```rust
// crates/gatekeeper/tests/check_retries.rs: cargo finds it; no list names it
mod common;

use common::{CONFIG, OK, gk, repo};

#[test]
fn a_gate_that_fails_once_is_run_again() {
    let root = repo("check-retries", CONFIG, &[("ok", OK)]);
    let (code, out) = gk(&root, &["check"], &[]);
    …
}
```

`tests/check.rs` holds the verb's own tests (a run, a skip, the exit codes, `list`, `ci plan`) and is frozen.

## A test needs a gate

```rust
fn always_passing(name: &str) -> Gate {
    let file = toml::from_str("about = \"passes\"\nfix = \"none\"\nbudget_secs = 5\nrun = \"true\"\n");
    let pack = toml::from_str("about = \"core\"\nplatform = \"linux\"\n");
    let id = GateId::new(PackId::Core, name).expect("id");
    Gate::from_file(id, file.expect("gate file"), &pack.expect("pack file")).expect("gate")
}
```

A new gate-file key changes no test. A count is taken from what is counted:

```rust
let planned: usize = plan.jobs.iter().map(|j| j.gates.len()).sum();
…
assert_eq!(gates.len(), planned);
```

## A pull request adds an arch rule, a config table of this repo, a CI step

It edits `.drover/arch.toml`, `.gatekeeper/config.toml` or `gates.yml`, as today. Each is shared: two such pull
requests may meet there, and the one that merges second takes an update round. None may grow past its limit.

## A record

A pull request that changes what an approved ADR decided writes a new ADR, or a new file in the old one's
folder. It does not edit the old text to match today's tree: a removal is noted where it is decided.
