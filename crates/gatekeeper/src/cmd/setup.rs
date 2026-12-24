use crate::cli::{self, Args, say};
use gatekeeper_engine::{Error, Result, setup};
use std::process::ExitCode;

/// `setup --json`: one JSON line per gap the repo or this tool has; nothing when it is set up or uses no gatekeeper.
pub fn run(args: &[String]) -> Result<ExitCode> {
    if !Args::parse(args, &[], &["--json"])?.has("--json") {
        return Err(Error("setup needs --json".into()));
    }
    for gap in setup::gaps(&cli::root()?)? {
        say(&serde_json::to_string(&gap)?);
    }
    Ok(ExitCode::SUCCESS)
}
