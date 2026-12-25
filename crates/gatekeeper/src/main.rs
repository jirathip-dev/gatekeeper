use gatekeeper::{Caller, run};
use gatekeeper_engine::programs::Host;
use gatekeeper_engine::repo::Git;
use std::io::Write as _;
use std::process::ExitCode;
use std::sync::Arc;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let err = |line: &str| drop(writeln!(std::io::stderr(), "{line}"));
    let root = match std::env::current_dir() {
        Ok(root) => root,
        Err(e) => {
            err(&format!("gatekeeper: current directory: {e}"));
            return ExitCode::from(2);
        }
    };
    let caller = Caller {
        repo: Arc::new(Git::at(&root)),
        programs: Arc::new(Host),
        root,
        var: &|name| std::env::var_os(name),
        out: &|line| drop(writeln!(std::io::stdout(), "{line}")),
        err: &err,
    };
    ExitCode::from(run(&args, &caller))
}
