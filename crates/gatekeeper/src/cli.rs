use gatekeeper_engine::cache::{self, Ident, Results};
use gatekeeper_engine::run::{self, RunCtx};
use gatekeeper_engine::{Error, config};
use gatekeeper_model::{
    CacheMode, Config, Event, Facts, Filter, GateId, Host, Off, PackId, Shard, Trigger, When,
};
use std::env;
use std::fmt::Display;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::{Duration, SystemTime};

pub fn say(line: &str) {
    writeln!(std::io::stdout(), "{line}").ok();
}

pub fn usage_error(e: &impl Display) -> ExitCode {
    writeln!(std::io::stderr(), "gatekeeper: {e}").ok();
    ExitCode::from(2)
}

pub fn exit(failed: bool) -> ExitCode {
    ExitCode::from(u8::from(failed))
}

pub(crate) fn say_gate(word: &str, id: &GateId, rest: impl Display) {
    say(&format!("{:<24} {rest}", format!("{word:<5} {id}")));
}

/// Parsed `--flag value` pairs and bare `--switch`es; anything else is a usage error.
pub struct Args {
    values: Vec<(String, String)>,
    switches: Vec<String>,
}

impl Args {
    pub fn parse(args: &[String], valued: &[&str], switches: &[&str]) -> Result<Args, Error> {
        let mut out = Args {
            values: Vec::new(),
            switches: Vec::new(),
        };
        let mut it = args.iter();
        while let Some(arg) = it.next() {
            if valued.contains(&arg.as_str()) {
                let v = it
                    .next()
                    .ok_or_else(|| Error(format!("{arg} needs a value")))?;
                out.values.push((arg.clone(), v.clone()));
            } else if switches.contains(&arg.as_str()) {
                out.switches.push(arg.clone());
            } else {
                return Err(Error(format!("unexpected argument `{arg}`")));
            }
        }
        Ok(out)
    }

    pub fn value(&self, flag: &str) -> Option<&str> {
        let last = self.values.iter().rev().find(|(f, _)| f == flag);
        last.map(|(_, v)| v.as_str())
    }

    pub fn need(&self, verb: &str, flag: &str, value: &str) -> Result<&str, Error> {
        self.value(flag)
            .ok_or_else(|| Error(format!("{verb} needs {flag}{value}")))
    }

    pub fn values<'a>(&'a self, flag: &'a str) -> impl Iterator<Item = &'a str> {
        self.values
            .iter()
            .filter(move |(f, _)| f == flag)
            .map(|(_, v)| v.as_str())
    }

    pub fn has(&self, switch: &str) -> bool {
        self.switches.iter().any(|s| s == switch)
    }

    pub fn filter(&self) -> Result<Filter, Error> {
        let packs = self
            .values("--pack")
            .flat_map(str::split_whitespace)
            .map(|p| PackId::parse(p).ok_or_else(|| Error(format!("--pack {p}: no such pack"))))
            .collect::<Result<_, _>>()?;
        let own = |flag: &str| self.value(flag).map(str::to_owned);
        let gate = own("--gate").map(GateId::try_from).transpose()?;
        let shard = own("--shard").map(Shard::try_from).transpose()?;
        Ok(Filter {
            packs,
            gate,
            leg: own("--leg"),
            shard,
            trigger: Trigger::default(),
            when: if self.has("--nightly") {
                When::Nightly
            } else {
                When::Always
            },
            today: Some(read_facts()?.today),
        })
    }

    /// `ci` with `--ci`, warm when an earlier run's out folder is under `target/`; else a lane's, whatever the environment says.
    pub fn host(&self, root: &Path) -> Host {
        if self.has("--ci") {
            Host::Ci {
                warm_cache: run::out_dir(root).is_dir(),
            }
        } else {
            Host::Lane
        }
    }

    /// Which run this is: a lane's, or with `--ci` a pull request's (`--pr N`), a push's (`--push BRANCH`) or another.
    pub fn event(&self) -> Result<Event, Error> {
        let pr = self.value("--pr").map(|n| {
            n.parse()
                .map_err(|_| Error(format!("--pr {n}: a pull request number")))
        });
        match (self.has("--ci"), pr.transpose()?, self.value("--push")) {
            (false, None, None) => Ok(Event::Lane),
            (false, ..) => Err(Error("--pr and --push need --ci".into())),
            (true, Some(_), Some(_)) => Err(Error("give --pr or --push, not both".into())),
            (true, Some(number), None) => Ok(Event::PullRequest { number }),
            (true, None, Some(branch)) => Ok(Event::Push {
                branch: branch.to_owned(),
            }),
            (true, None, None) => Ok(Event::Other),
        }
    }
}

pub fn root() -> Result<PathBuf, Error> {
    env::current_dir().map_err(|e| Error(format!("current directory: {e}")))
}

/// A lane's run of the repo: its config and tools, what the environment says and the checked-out branch.
pub fn lane(root: &Path, config: Config) -> Result<RunCtx, Error> {
    let mut cx = RunCtx::lane(root, &cache());
    cx.facts = read_facts()?;
    cx.facts.head_ref = run::head_ref(root);
    cx.tools = config::tools(&config, root);
    cx.config = config;
    Ok(cx)
}

fn read_facts() -> Result<Facts, Error> {
    Facts::read(&|name| env::var(name).ok(), SystemTime::now()).map_err(Error)
}

/// When the job started: `GATEKEEPER_JOB_START`, epoch seconds, stamped by the job's first step or the wrapper.
pub fn job_start() -> Option<SystemTime> {
    let secs = env::var("GATEKEEPER_JOB_START").ok()?;
    let secs = secs.trim().parse().ok()?;
    SystemTime::UNIX_EPOCH.checked_add(Duration::from_secs(secs))
}

pub fn cache() -> PathBuf {
    let base = env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .or_else(|| env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache")))
        .unwrap_or_else(env::temp_dir);
    base.join("gatekeeper")
}

/// The run's cache mode, and with it on, where records live and what proves a pass: `--results` in CI, the host folder on a lane.
pub fn results(
    config: &Config,
    args: &Args,
    root: &Path,
) -> Result<(CacheMode, Option<Results>), Error> {
    let event = args.event()?;
    let (full, off) = (args.has("--all"), args.has("--no-cache"));
    let mode = cache::mode(
        config.cache.as_ref(),
        &event,
        full,
        off,
        &config.integration,
    );
    let store = match (args.value("--results"), &event) {
        (Some(dir), _) => PathBuf::from(dir),
        (None, Event::Lane) => self::cache().join("results"),
        (None, _) => return Ok((CacheMode::Off(Off::NotConfigured), None)),
    };
    let (CacheMode::Use { read, write }, Some(cfg)) = (&mode, &config.cache) else {
        return Ok((mode, None));
    };
    let now = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH);
    let now = now.map_or(0, |d| d.as_secs());
    let results = Results {
        store,
        read: read.clone(),
        write: *write,
        config: cfg.clone(),
        now,
        salt: (now / 60).to_string(),
        ident: Ident::current(root, &config::tools(config, root)),
        inputs: cache::inputs::read(root)?,
    };
    Ok((mode, Some(results)))
}
