use crate::cli::{self, Args, say};
use gatekeeper_engine::{Error, setup};
use std::process::ExitCode;

/// `setup --json`: one JSON line per gap the repo or this tool has; nothing when it is set up or uses no gatekeeper.
pub fn run(args: &[String]) -> ExitCode {
    let lines = Args::parse(args, &[], &["--json"]).and_then(|a| {
        if !a.has("--json") {
            return Err(Error("setup needs --json".into()));
        }
        setup::gaps(&cli::root()?)?
            .iter()
            .map(|g| serde_json::to_string(g).map_err(|e| Error(e.to_string())))
            .collect::<Result<Vec<_>, _>>()
    });
    match lines {
        Ok(lines) => {
            for line in &lines {
                say(line);
            }
            ExitCode::SUCCESS
        }
        Err(e) => cli::usage_error(&e),
    }
}
