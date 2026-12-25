use gatekeeper_engine::cache::{self, Ident, Results, inputs::Inputs};
use gatekeeper_engine::programs::Programs;
use gatekeeper_engine::repo::Repo;
use gatekeeper_engine::run::{self, RunCtx};
use gatekeeper_engine::{Error, config};
use gatekeeper_model::{
    CacheMode, Config, Event, Facts, Filter, GateId, Host, Off, PackId, Shard, Trigger, When,
};
use std::env;
use std::ffi::OsString;
use std::fmt::Display;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

/// Who calls the command: the folder, its repo, what starts a program, the environment, where a line of each stream goes.
pub struct Caller<'a> {
    pub root: PathBuf,
    pub repo: Arc<dyn Repo>,
    pub programs: Arc<dyn Programs>,
    pub var: &'a dyn Fn(&str) -> Option<OsString>,
    pub out: &'a dyn Fn(&str),
    pub err: &'a dyn Fn(&str),
}

pub fn exit(failed: bool) -> u8 {
    u8::from(failed)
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

    pub fn filter(&self, caller: &Caller) -> Result<Filter, Error> {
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
            today: Some(caller.read_facts()?.today),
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

impl Caller<'_> {
    pub(crate) fn say(&self, line: &str) {
        (self.out)(line);
    }

    pub(crate) fn say_gate(&self, word: &str, id: &GateId, rest: impl Display) {
        self.say(&format!("{:<24} {rest}", format!("{word:<5} {id}")));
    }

    pub(crate) fn usage_error(&self, e: &impl Display) -> u8 {
        (self.err)(&format!("gatekeeper: {e}"));
        2
    }

    fn text(&self, name: &str) -> Option<String> {
        (self.var)(name)?.into_string().ok()
    }

    fn read_facts(&self) -> Result<Facts, Error> {
        Facts::read(&|name| self.text(name), SystemTime::now()).map_err(Error)
    }

    pub(crate) fn lane(&self, config: Config) -> Result<RunCtx, Error> {
        let mut cx = RunCtx::lane(&self.root, &self.cache());
        cx.repo = Arc::clone(&self.repo);
        cx.programs = Arc::clone(&self.programs);
        cx.facts = self.read_facts()?;
        cx.facts.head_ref = self.repo.branch();
        cx.tools = config::tools(&config, &self.root);
        cx.config = config;
        Ok(cx)
    }

    pub(crate) fn job_start(&self) -> Option<SystemTime> {
        let secs = self.text("GATEKEEPER_JOB_START")?.trim().parse().ok()?;
        SystemTime::UNIX_EPOCH.checked_add(Duration::from_secs(secs))
    }

    pub(crate) fn cache(&self) -> PathBuf {
        let base = (self.var)("XDG_CACHE_HOME").map(PathBuf::from);
        let home = || Some(PathBuf::from((self.var)("HOME")?).join(".cache"));
        let base = base.or_else(home).unwrap_or_else(env::temp_dir);
        base.join("gatekeeper")
    }

    pub(crate) fn ident(&self, config: &Config, inputs: &Inputs) -> Result<Ident, Error> {
        let real = |p: &Path| p.canonicalize().ok();
        let built = (self.var)("GATEKEEPER_CHECKOUT").and_then(|p| real(Path::new(&p)));
        let here = built.is_some() && built == real(&self.root);
        let source = here.then(|| inputs.source(&self.root)).transpose()?;
        let own = config::tools(config, &self.root);
        Ident::current(&self.root, &own, source, &*self.programs)
    }
}

/// The run's cache mode, and with it on, where records live and what proves a pass: `--results` in CI, the host folder on a lane.
pub fn results(
    config: &Config,
    args: &Args,
    caller: &Caller,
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
        (Some(dir), _) => caller.root.join(dir),
        (None, Event::Lane) => caller.cache().join("results"),
        (None, _) => return Ok((CacheMode::Off(Off::NotConfigured), None)),
    };
    let (CacheMode::Use { read, write }, Some(cfg)) = (&mode, &config.cache) else {
        return Ok((mode, None));
    };
    let inputs = cache::inputs::read(&caller.root, &*caller.repo)?;
    let ident = caller.ident(config, &inputs)?;
    let now = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH);
    let now = now.map_or(0, |d| d.as_secs());
    let results = Results {
        store,
        read: read.clone(),
        write: *write,
        config: cfg.clone(),
        now,
        salt: (now / 60).to_string(),
        ident,
        inputs,
    };
    Ok((mode, Some(results)))
}
