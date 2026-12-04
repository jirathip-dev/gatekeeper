use crate::cli::{self, say};
use gatekeeper_engine::run::RunCtx;
use gatekeeper_engine::{Error, baseline, config, packs};
use gatekeeper_model::GateId;
use std::process::ExitCode;

fn write(args: &[String]) -> Result<baseline::Written, Error> {
    let [id] = args else {
        return Err(Error(
            "baseline needs one gate id: baseline <pack/name>".into(),
        ));
    };
    let id = GateId::try_from(id.clone()).map_err(Error)?;
    let root = cli::root()?;
    let config = config::load(&root)?;
    let gates = packs::configured(&config, &root)?;
    let gate = gates
        .iter()
        .find(|g| g.id == id)
        .ok_or_else(|| Error(format!("{id}: no such gate")))?;
    let mut cx = RunCtx::lane(&root, &cli::cache());
    cx.facts = cli::facts(&root)?;
    cx.tools = config::tools(&config, &root);
    cx.config = config;
    baseline::write(gate, &cx)
}

/// `baseline <gate>`: list the gate's findings once; after that only drop the fixed ones.
pub fn run(args: &[String]) -> ExitCode {
    let written = match write(args) {
        Ok(w) => w,
        Err(e) => return cli::usage_error(&e),
    };
    let root = cli::root().unwrap_or_default();
    let path = written.path.strip_prefix(&root).unwrap_or(&written.path);
    match written.lines {
        _ if written.note.is_some() => {
            say(&format!(
                "{}: {}",
                path.display(),
                written.note.unwrap_or_default()
            ));
        }
        0 => say(&format!("{}: no findings listed, no file", path.display())),
        n => say(&format!("{}: {n} findings", path.display())),
    }
    for line in &written.unlisted {
        say(&format!("new   {line}"));
    }
    if !written.unlisted.is_empty() {
        say(&format!(
            "{} new findings are not listed: a baseline only shrinks, fix them",
            written.unlisted.len()
        ));
    }
    cli::exit(!written.unlisted.is_empty())
}
