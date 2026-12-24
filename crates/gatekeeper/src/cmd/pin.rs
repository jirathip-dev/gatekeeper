use crate::cli::{self, say};
use gatekeeper_engine::{Error, Result, pin, run};
use std::io::Write as _;
use std::process::ExitCode;

/// `pin <version>|latest`: check that release's signed list, then write `[pin]`, the `uses:` lines and the wrapper; `pin --outdated` exits 1 when a newer one verifies, 2 naming a newer one it refuses.
pub fn run(args: &[String]) -> Result<ExitCode> {
    let [arg] = args else {
        return Err(Error(
            "usage: gatekeeper pin <version>|latest|--outdated".into(),
        ));
    };
    let root = cli::root()?;
    let (scratch, cache) = (run::out_dir(&root).join("pin"), cli::cache());
    if arg == "--outdated" {
        let newer = pin::outdated(&root, &scratch, &cache);
        let newer = newer.map_err(|e| Error(format!("pin --outdated: {e}")))?;
        if let Some(line) = &newer {
            say(line);
        }
        return Ok(cli::exit(newer.is_some()));
    }
    let pinned = pin::pin(&root, arg, &scratch, &cache);
    match &pinned {
        Ok(lines) => lines.iter().for_each(|l| say(l)),
        Err(e) => drop(writeln!(std::io::stderr(), "gatekeeper pin: {e}")),
    }
    Ok(cli::exit(pinned.is_err()))
}
