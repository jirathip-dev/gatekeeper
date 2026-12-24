use crate::cli::{self, say};
use gatekeeper_engine::run::RunCtx;
use gatekeeper_engine::{Error, Result, baseline, config, packs};
use gatekeeper_model::GateId;
use std::process::ExitCode;

/// `baseline <gate>`: list the gate's findings once; after that only drop the fixed ones.
pub fn run(args: &[String]) -> Result<ExitCode> {
    let [id] = args else {
        return Err(Error(
            "baseline needs one gate id: baseline <pack/name>".into(),
        ));
    };
    let id = GateId::try_from(id.clone())?;
    let root = cli::root()?;
    let config = config::load(&root)?;
    let gates = packs::configured(&config, &root)?;
    let gate = gates.iter().find(|g| g.id == id);
    let gate = gate.ok_or_else(|| Error(format!("{id}: no such gate")))?;
    let mut cx = RunCtx::lane(&root, &cli::cache());
    cx.facts = cli::facts(&root)?;
    cx.tools = config::tools(&config, &root);
    cx.config = config;
    let written = baseline::write(gate, &cx)?;
    let path = written.path.strip_prefix(&root).unwrap_or(&written.path);
    let said = written.note.unwrap_or_else(|| match written.lines {
        0 => "no findings listed, no file".to_owned(),
        n => format!("{n} findings"),
    });
    say(&format!("{}: {said}", path.display()));
    for line in &written.unlisted {
        say(&format!("new   {line}"));
    }
    let n = written.unlisted.len();
    if n > 0 {
        say(&format!(
            "{n} new findings are not listed: a baseline only shrinks, fix them"
        ));
    }
    Ok(cli::exit(n > 0))
}
