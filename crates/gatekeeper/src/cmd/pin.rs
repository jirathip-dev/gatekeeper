use crate::Caller;
use crate::cli;
use gatekeeper_engine::{Error, Result, pin, run};

/// `pin <version>|latest`: check that release's signed list, then write `[pin]`, the `uses:` lines and the wrapper; `pin --outdated` exits 1 when a newer one verifies, 2 naming a newer one it refuses.
pub fn run(args: &[String], caller: &Caller) -> Result<u8> {
    let [arg] = args else {
        return Err(Error(
            "usage: gatekeeper pin <version>|latest|--outdated".into(),
        ));
    };
    let root = caller.root.clone();
    let (scratch, cache) = (run::out_dir(&root).join("pin"), caller.cache());
    if arg == "--outdated" {
        let newer = pin::outdated(&root, &scratch, (&cache, &*caller.programs));
        let newer = newer.map_err(|e| Error(format!("pin --outdated: {e}")))?;
        if let Some(line) = &newer {
            caller.say(line);
        }
        return Ok(cli::exit(newer.is_some()));
    }
    let pinned = pin::pin(&root, arg, &scratch, (&cache, &*caller.programs));
    match &pinned {
        Ok(lines) => lines.iter().for_each(|l| caller.say(l)),
        Err(e) => (caller.err)(&format!("gatekeeper pin: {e}")),
    }
    Ok(cli::exit(pinned.is_err()))
}
