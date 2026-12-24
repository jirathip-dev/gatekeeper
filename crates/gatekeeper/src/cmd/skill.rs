use crate::cli::{Args, say};
use gatekeeper_engine::{Result, skill};
use std::path::Path;
use std::process::ExitCode;

/// `skill --to DIR`: write this version's skill to `DIR/gatekeeper/`.
pub fn run(args: &[String]) -> Result<ExitCode> {
    let args = Args::parse(args, &["--to"], &[])?;
    let files = skill::write(Path::new(args.need("skill", "--to", " <dir>")?))?;
    let (examples, docs): (Vec<_>, Vec<_>) =
        files.iter().partition(|f| f.path.starts_with("examples/"));
    let docs = docs.iter().map(|f| format!("gatekeeper/{}", f.path));
    let docs: Vec<String> = docs.collect();
    say(&format!(
        "wrote {}, gatekeeper/examples/ ({})",
        docs.join(", "),
        examples.len()
    ));
    Ok(ExitCode::SUCCESS)
}
