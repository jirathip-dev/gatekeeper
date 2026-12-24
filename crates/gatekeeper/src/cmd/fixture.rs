use crate::cli::{Args, say};
use gatekeeper_engine::{Error, Result, selftest};
use std::path::Path;
use std::process::ExitCode;

/// `fixture <pack>/<gate>/<case> --to DIR`: write one fixture case's files to `DIR`.
pub fn run(args: &[String]) -> Result<ExitCode> {
    let Some((id, rest)) = args.split_first() else {
        return Err(Error(
            "fixture needs <pack>/<gate>/<case> --to <dir>".into(),
        ));
    };
    let args = Args::parse(rest, &["--to"], &[])?;
    let files = selftest::write_case(id, Path::new(args.need("fixture", "--to", " <dir>")?))?;
    say(&format!("wrote {}", files.join(", ")));
    Ok(ExitCode::SUCCESS)
}
