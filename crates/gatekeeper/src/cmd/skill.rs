use crate::Caller;
use crate::cli::Args;
use gatekeeper_engine::{Result, skill};

/// `skill --to DIR`: write this version's skill to `DIR/gatekeeper/`.
pub fn run(args: &[String], caller: &Caller) -> Result<u8> {
    let args = Args::parse(args, &["--to"], &[])?;
    let files = skill::write(&caller.root.join(args.need("skill", "--to", " <dir>")?))?;
    let (examples, docs): (Vec<_>, Vec<_>) =
        files.iter().partition(|f| f.path.starts_with("examples/"));
    let docs = docs.iter().map(|f| format!("gatekeeper/{}", f.path));
    let docs: Vec<String> = docs.collect();
    caller.say(&format!(
        "wrote {}, gatekeeper/examples/ ({})",
        docs.join(", "),
        examples.len()
    ));
    Ok(0)
}
