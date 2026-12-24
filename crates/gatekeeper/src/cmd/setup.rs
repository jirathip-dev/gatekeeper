use crate::Caller;
use crate::cli::Args;
use gatekeeper_engine::{Error, Result, setup};

/// `setup --json`: one JSON line per gap the repo or this tool has; nothing when it is set up or uses no gatekeeper.
pub fn run(args: &[String], caller: &Caller) -> Result<u8> {
    if !Args::parse(args, &[], &["--json"])?.has("--json") {
        return Err(Error("setup needs --json".into()));
    }
    for gap in setup::gaps(&caller.root)? {
        caller.say(&serde_json::to_string(&gap)?);
    }
    Ok(0)
}
