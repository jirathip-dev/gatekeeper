use crate::Caller;
use gatekeeper_engine::{Error, Result, config, run};
use gatekeeper_model::PackId;

/// `supabase status`, `supabase apply --target dev|prod`: the migration ledger, by the pack's scripts.
pub fn run(args: &[String], caller: &Caller) -> Result<u8> {
    let Some((verb @ ("status" | "apply"), rest)) =
        args.split_first().map(|(v, rest)| (v.as_str(), rest))
    else {
        return Err(Error(
            "usage: supabase status | supabase apply --target dev|prod".into(),
        ));
    };
    let root = caller.root.clone();
    let mut rest = rest.to_vec();
    rest.extend(["--integration".into(), config::load(&root)?.integration]);
    let code = run::script(&root, PackId::Supabase, &format!("{verb}.ts"), &rest)?;
    Ok(u8::try_from(code).unwrap_or(1))
}
