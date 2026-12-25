use crate::cache::Results;
use crate::programs::{self, Programs};
use crate::repo::{Git, Repo};
use crate::{Error, Result, fetch, runner};
use gatekeeper_model::{Config, Date, Facts, Host, Platform, SwiftPack, TsPack};
use std::cell::OnceCell;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Output;
use std::sync::Arc;
use std::time::SystemTime;

/// What a built-in check reads: the repo, its scratch folder, the tool cache, the config, the facts, the base, the PR's body; where it notes a summary.
pub struct CheckCx<'a> {
    pub root: &'a Path,
    pub repo: &'a dyn Repo,
    pub programs: &'a dyn Programs,
    pub scratch: &'a Path,
    pub cache: &'a Path,
    pub tools: &'a BTreeMap<String, PathBuf>,
    pub config: &'a Config,
    pub facts: &'a Facts,
    pub base: Option<&'a str>,
    pub pr_body: Option<&'a Path>,
    pub note: &'a OnceCell<String>,
    /// The project roots this run covers; empty for every project.
    pub projects: &'a [String],
    /// What a gate command sees: [`RunCtx::gate_env`].
    pub env: Vec<(String, String)>,
}

impl CheckCx<'_> {
    /// # Errors
    pub fn ts(&self) -> Result<&TsPack> {
        self.config.ts.as_ref().ok_or_else(|| {
            Error("the ts pack's checks need [ts] in .gatekeeper/config.toml".into())
        })
    }

    pub(crate) fn ts_installed(&self) -> Result<&TsPack> {
        let ts = self.ts()?;
        let install = self.programs.sh(&ts.install, self.root)?;
        if !install.status.success() {
            let why = runner::stderr(&install);
            return Err(Error(format!(
                "[ts] install `{}` failed: {why}",
                ts.install
            )));
        }
        Ok(ts)
    }

    /// # Errors
    pub fn swift(&self) -> Result<&SwiftPack> {
        self.config.swift.as_ref().ok_or_else(|| {
            Error("the swift pack's checks need [swift] in .gatekeeper/config.toml".into())
        })
    }

    /// # Errors
    pub fn tool(&self, name: &str) -> Result<PathBuf> {
        fetch::resolve(name, (self.cache, self.programs), self.tools)
    }

    pub(crate) fn capture(&self, tool: &str, args: &[&str]) -> Result<Output> {
        let tool = self.tool(tool)?;
        self.output(&tool.to_string_lossy(), args)
    }

    pub(crate) fn output(&self, program: &str, args: &[&str]) -> Result<Output> {
        self.programs.capture(program, args, (self.root, &[]))
    }

    pub(crate) fn say(&self, note: impl Into<String>) {
        self.note.set(note.into()).ok();
    }
}

/// Where and how a plan runs; `out` takes the logs and `report.json`.
#[non_exhaustive]
pub struct RunCtx {
    pub root: PathBuf,
    pub repo: Arc<dyn Repo>,
    pub programs: Arc<dyn Programs>,
    pub out: PathBuf,
    pub cache: PathBuf,
    /// The repo's config, whole.
    pub config: Config,
    /// What the environment says; a fixture case's from its `env`.
    pub facts: Facts,
    pub base: Option<String>,
    pub pr_body: Option<PathBuf>,
    pub host: Host,
    pub job_start: Option<SystemTime>,
    /// The reports and kept files of the leg an `after` job waits for, downloaded in CI.
    pub after_reports: Option<PathBuf>,
    /// `None` when this run neither reads nor writes the result cache.
    pub results: Option<Results>,
    /// `[tools]`: the tools this repo builds itself, by absolute path.
    pub tools: BTreeMap<String, PathBuf>,
    /// The platform this host is: a gate of another fails `needs <platform>`.
    pub platform: Platform,
    /// Set for every step: a fixture case's `env`.
    pub env: Vec<(String, String)>,
    /// `--timings`: the integration entry: a sharded `[select]` gate's times, one `<gate>.json` each, and `health.json`.
    pub timings: Option<PathBuf>,
}

impl RunCtx {
    /// What a built-in check of this run reads.
    #[must_use]
    pub fn check<'a>(
        &'a self,
        scratch: &'a Path,
        note: &'a OnceCell<String>,
        projects: &'a [String],
    ) -> CheckCx<'a> {
        CheckCx {
            root: &self.root,
            repo: &*self.repo,
            programs: &*self.programs,
            scratch,
            cache: &self.cache,
            tools: &self.tools,
            config: &self.config,
            facts: &self.facts,
            base: self.base.as_deref(),
            pr_body: self.pr_body.as_deref(),
            note,
            projects,
            env: self.gate_env(),
        }
    }

    pub(crate) fn tool(&self, name: &str) -> Result<PathBuf> {
        fetch::resolve(name, (&self.cache, &*self.programs), &self.tools)
    }

    pub(crate) fn body(&self) -> Option<String> {
        let path = self.pr_body.as_ref()?;
        Some(path.to_string_lossy().into_owned())
    }

    /// What every gate command sees: `env` and `GATEKEEPER_HOST`, `lane` or `ci`.
    #[must_use]
    pub fn gate_env(&self) -> Vec<(String, String)> {
        let host = if self.host == Host::Lane {
            "lane"
        } else {
            "ci"
        };
        let mut env = self.env.clone();
        env.push(("GATEKEEPER_HOST".into(), host.into()));
        env
    }

    /// A lane's plain run of the repo at `root`: no base, no result cache, this host's platform.
    #[must_use]
    pub fn lane(root: &Path, cache: &Path) -> RunCtx {
        RunCtx {
            root: root.to_path_buf(),
            repo: Arc::new(Git::at(root)),
            programs: Arc::new(programs::Host),
            out: out_dir(root),
            cache: cache.to_path_buf(),
            config: Config::default(),
            facts: Facts::on(Date::utc(SystemTime::now())),
            base: None,
            pr_body: None,
            host: Host::Lane,
            job_start: None,
            after_reports: None,
            results: None,
            tools: BTreeMap::new(),
            platform: platform(),
            env: Vec::new(),
            timings: None,
        }
    }
}

/// The platform this binary runs on.
#[must_use]
pub fn platform() -> Platform {
    if cfg!(target_os = "macos") {
        Platform::Macos
    } else {
        Platform::Linux
    }
}

#[must_use]
pub fn out_dir(root: &Path) -> PathBuf {
    root.join("target/gatekeeper")
}

#[cfg(test)]
mod tests;
