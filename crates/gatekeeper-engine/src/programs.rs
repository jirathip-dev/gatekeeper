use crate::runner::{self, Env};
use crate::{Error, Result};
use std::fs::File;
use std::io::Write as _;
use std::path::Path;
use std::process::Output;
use std::time::{Duration, Instant};

pub use crate::runner::Ended;

/// One program to start: its name or path, its arguments, its folder, what its environment adds.
pub struct Call<'a> {
    pub program: &'a str,
    pub args: &'a [String],
    pub cwd: &'a Path,
    pub env: &'a Env,
    /// Whether its children are a group that ends with it, at its exit, its deadline or the end of this process.
    pub group: bool,
}

/// What starts a program: [`Host`] in a run, a stand-in in a case.
#[expect(clippy::missing_errors_doc, reason = "each error is the host's own")]
pub trait Programs: Send + Sync {
    fn start(&self, call: &Call, log: &mut File, deadline: Instant) -> Result<Ended>;
    fn output(&self, call: &Call) -> Result<Output>;
    fn now(&self) -> Instant;
}

/// The programs of this host.
pub struct Host;

impl Programs for Host {
    fn start(&self, call: &Call, log: &mut File, deadline: Instant) -> Result<Ended> {
        runner::start(call, log, deadline)
    }

    fn output(&self, call: &Call) -> Result<Output> {
        runner::output(call)
    }

    fn now(&self) -> Instant {
        Instant::now()
    }
}

fn script(line: &str, args: &[String]) -> Vec<String> {
    let mut all = vec!["-c".to_owned(), line.to_owned(), "sh".to_owned()];
    all.extend_from_slice(args);
    all
}

impl dyn Programs + '_ {
    pub(crate) fn logged(
        &self,
        (program, args): (&str, &[String]),
        (cwd, env, group): (&Path, &Env, bool),
        log: &mut File,
        deadline: Instant,
    ) -> Result<Ended> {
        let failed = |e: std::io::Error| Error(e.to_string());
        writeln!(log, "$ {program} {}", args.join(" ")).map_err(failed)?;
        let call = Call {
            program,
            args,
            cwd,
            env,
            group,
        };
        let ended = self.start(&call, log, deadline)?;
        if ended == Ended::Timeout {
            writeln!(log, "killed: over five times the budget").map_err(failed)?;
        }
        Ok(ended)
    }

    pub(crate) fn shell(
        &self,
        line: &str,
        (cwd, env, args, group): (&Path, &Env, &[String], bool),
        log: &mut File,
        deadline: Instant,
    ) -> Result<Ended> {
        self.logged(
            ("sh", &script(line, args)),
            (cwd, env, group),
            log,
            deadline,
        )
    }

    pub(crate) fn capture(
        &self,
        program: &str,
        args: &[&str],
        (cwd, env): (&Path, &Env),
    ) -> Result<Output> {
        let args: Vec<String> = args.iter().map(|a| (*a).to_owned()).collect();
        self.output(&Call {
            program,
            args: &args,
            cwd,
            env,
            group: false,
        })
    }

    pub(crate) fn ok(&self, program: &str, args: &[&str], cwd: &Path) -> Result<String> {
        let out = self.capture(program, args, (cwd, &[]))?;
        runner::passed(program, args, &out)
    }

    pub(crate) fn since(&self, start: Instant) -> Duration {
        self.now().saturating_duration_since(start)
    }

    pub(crate) fn sh(&self, line: &str, cwd: &Path) -> Result<Output> {
        self.capture("sh", &["-c", line], (cwd, &[]))
    }
}
