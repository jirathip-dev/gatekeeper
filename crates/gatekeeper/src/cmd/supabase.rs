use crate::cli;
use gatekeeper_engine::{Error, Result, config, run};
use gatekeeper_model::PackId;
use std::process::ExitCode;

/// `supabase status`, `supabase apply --target dev|prod`: the migration ledger, by the pack's scripts.
pub fn run(args: &[String]) -> Result<ExitCode> {
    let Some((verb @ ("status" | "apply"), rest)) =
        args.split_first().map(|(v, rest)| (v.as_str(), rest))
    else {
        return Err(Error(
            "usage: supabase status | supabase apply --target dev|prod".into(),
        ));
    };
    let root = cli::root()?;
    let mut rest = rest.to_vec();
    rest.extend(["--integration".into(), config::load(&root)?.integration]);
    let code = run::script(&root, PackId::Supabase, &format!("{verb}.ts"), &rest)?;
    Ok(ExitCode::from(u8::try_from(code).unwrap_or(1)))
}
