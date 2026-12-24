use crate::Caller;
use crate::cli::Args;
use gatekeeper_engine::{Error, Result, selftest};

/// `fixture <pack>/<gate>/<case> --to DIR`: write one fixture case's files to `DIR`.
pub fn run(args: &[String], caller: &Caller) -> Result<u8> {
    let Some((id, rest)) = args.split_first() else {
        return Err(Error(
            "fixture needs <pack>/<gate>/<case> --to <dir>".into(),
        ));
    };
    let args = Args::parse(rest, &["--to"], &[])?;
    let files = selftest::write_case(
        id,
        &caller.root.join(args.need("fixture", "--to", " <dir>")?),
    )?;
    caller.say(&format!("wrote {}", files.join(", ")));
    Ok(0)
}
