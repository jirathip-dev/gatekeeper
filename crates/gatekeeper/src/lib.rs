mod cli;
mod cmd;

pub use cli::Caller;

/// Runs one command line, without the program's name, and gives its exit code.
#[must_use]
pub fn run(args: &[String], caller: &Caller) -> u8 {
    let verbs: Vec<&str> = cmd::RUN.iter().map(|(verb, _)| *verb).collect();
    let usage = format!("usage: gatekeeper <{}> [options]", verbs.join("|"));
    let Some((verb, rest)) = args.split_first() else {
        return caller.usage_error(&usage);
    };
    if verb == "--version" && rest.is_empty() {
        let build = gatekeeper_engine::BUILD.unwrap_or("unknown");
        caller.say(&format!(
            "gatekeeper {} ({build})",
            gatekeeper_engine::VERSION
        ));
        return 0;
    }
    match cmd::RUN.iter().find(|(name, _)| name == verb) {
        Some((_, run)) => run(rest, caller).unwrap_or_else(|e| caller.usage_error(&e)),
        None => caller.usage_error(&usage),
    }
}
