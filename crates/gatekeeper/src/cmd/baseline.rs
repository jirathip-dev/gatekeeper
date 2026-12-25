use crate::Caller;
use crate::cli;
use gatekeeper_engine::{Error, Result, baseline, config, packs};
use gatekeeper_model::GateId;

/// `baseline <gate>`: list the gate's findings once; after that only drop the fixed ones.
pub fn run(args: &[String], caller: &Caller) -> Result<u8> {
    let [id] = args else {
        return Err(Error(
            "baseline needs one gate id: baseline <pack/name>".into(),
        ));
    };
    let id = GateId::try_from(id.clone())?;
    let root = caller.root.clone();
    let config = config::load(&root)?;
    let gates = packs::configured(&config, &root)?;
    let gate = gates.iter().find(|g| g.id == id);
    let gate = gate.ok_or_else(|| Error(format!("{id}: no such gate")))?;
    let written = baseline::write(gate, &caller.lane(config)?)?;
    let path = written.path.strip_prefix(&root).unwrap_or(&written.path);
    let said = written.note.unwrap_or_else(|| match written.lines {
        0 => "no findings listed, no file".to_owned(),
        n => format!("{n} findings"),
    });
    caller.say(&format!("{}: {said}", path.display()));
    for line in &written.unlisted {
        caller.say(&format!("new   {line}"));
    }
    let n = written.unlisted.len();
    if n > 0 {
        caller.say(&format!(
            "{n} new findings are not listed: a baseline only shrinks, fix them"
        ));
    }
    Ok(cli::exit(n > 0))
}
