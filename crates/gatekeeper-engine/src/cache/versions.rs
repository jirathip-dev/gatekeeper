use crate::fetch::{self, sha256_hex};
use crate::programs::Programs;
use crate::{BUILD, Error, Result, VERSION, runner};
use gatekeeper_model::{Gate, Step};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// The folder a probe runs in and what starts it.
pub type On<'a> = (&'a Path, &'a dyn Programs);

/// Which gatekeeper on which platform, and each probe's output, run once a run.
pub struct Ident {
    pub engine: String,
    pub platform: String,
    pub probes: RefCell<BTreeMap<String, String>>,
}

fn program() -> Result<String> {
    let exe = std::env::current_exe().map_err(|e| Error(format!("this program: {e}")))?;
    let bytes = std::fs::read(&exe).map_err(|e| Error::at(&exe, e))?;
    Ok(format!("program {}", sha256_hex(&bytes)))
}

impl Ident {
    /// # Errors
    pub fn current(
        root: &Path,
        own: &BTreeMap<String, PathBuf>,
        source: Option<String>,
        programs: &dyn Programs,
    ) -> Result<Ident> {
        let mut engine = match BUILD {
            Some(build) => format!("release {VERSION} {build}"),
            None => format!("checkout {}", source.map_or_else(program, Ok)?),
        };
        for (tool, path) in own {
            let sum = std::fs::read(path).map_or_else(|e| e.to_string(), |b| sha256_hex(&b));
            engine.extend([" ", tool, "=", &sum]);
        }
        let mut ident = Ident {
            engine,
            platform: fetch::host_target().unwrap_or("other").to_owned(),
            probes: RefCell::default(),
        };
        let os = ident.probe("uname -sr", (root, programs));
        ident.platform.extend([" ", &os]);
        Ok(ident)
    }

    fn probe(&self, command: &str, (root, programs): On) -> String {
        if let Some(out) = self.probes.borrow().get(command) {
            return out.clone();
        }
        let out = match programs.sh(command, root) {
            Ok(o) if o.status.success() => runner::stdout(&o).trim().to_owned(),
            Ok(o) => format!("exit {}", o.status.code().unwrap_or(-1)),
            Err(e) => e.0,
        };
        self.probes.borrow_mut().insert(command.into(), out.clone());
        out
    }

    pub(crate) fn versions(&self, gate: &Gate, on: On) -> BTreeMap<String, String> {
        let setup = gate.setup.iter().map(|t| t.probe().to_owned());
        let commands = setup.chain(gate.versions.iter().cloned());
        let each = commands.map(|c| (c.clone(), self.probe(&c, on)));
        each.collect()
    }

    pub(crate) fn tools(&self, gate: &Gate) -> Result<BTreeMap<String, String>> {
        let named = gate.steps.iter().flat_map(|s| match s {
            Step::Tool { tool, .. } => vec![tool.as_str()],
            Step::Run { run } => fetch::named_in(run).collect(),
            Step::Check { .. } => Vec::new(),
        });
        let stub = |t: &str| self.probes.borrow().get(&format!("tool {t}")).cloned();
        named
            .map(|t| Ok((t.to_owned(), stub(t).map_or_else(|| fetch::pin(t), Ok)?)))
            .collect()
    }
}

#[cfg(test)]
mod tests;
