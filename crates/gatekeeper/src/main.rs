mod cli;
mod cmd;

use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let verbs: Vec<&str> = cmd::RUN.iter().map(|(verb, _)| *verb).collect();
    let usage = format!("usage: gatekeeper <{}> [options]", verbs.join("|"));
    let Some((verb, rest)) = args.split_first() else {
        return cli::usage_error(&usage);
    };
    if verb == "--version" && rest.is_empty() {
        let build = gatekeeper_engine::BUILD.unwrap_or("unknown");
        cli::say(&format!(
            "gatekeeper {} ({build})",
            gatekeeper_engine::VERSION
        ));
        return ExitCode::SUCCESS;
    }
    match cmd::RUN.iter().find(|(name, _)| name == verb) {
        Some((_, run)) => run(rest).unwrap_or_else(|e| cli::usage_error(&e)),
        None => cli::usage_error(&usage),
    }
}
