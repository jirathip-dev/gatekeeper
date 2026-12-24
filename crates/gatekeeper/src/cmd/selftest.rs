use crate::Caller;
use crate::cli::{self, Args};
use gatekeeper_engine::selftest::{self, Bench, GateResult};
use gatekeeper_engine::{Result, config, run};
use gatekeeper_model::{Host, PackId};
use std::collections::BTreeMap;
use std::sync::Arc;

fn show(caller: &Caller, r: &GateResult) {
    if let Some(why) = r.skipped {
        caller.say_gate("skip", &r.id, why);
        return;
    }
    if r.problems.is_empty() {
        caller.say_gate("ok", &r.id, format!("clean and {} cases", r.cases));
        return;
    }
    caller.say(&format!("FAIL  {}", r.id));
    for line in r.problems.iter().flat_map(|p| p.lines()) {
        caller.say(&format!("      {line}"));
    }
}

/// `selftest [--pack P] [--ci]`: every gate on its pack's base and on each of its cases.
pub fn run(args: &[String], caller: &Caller) -> Result<u8> {
    let args = Args::parse(args, &["--pack"], &["--ci"])?;
    let mut packs: Vec<PackId> = args.filter(caller)?.packs.into_iter().collect();
    if packs.is_empty() {
        packs = PackId::BUILT_IN.to_vec();
    }
    let root = caller.root.clone();
    let own = root.join(config::PATH).exists();
    let own = own.then(|| config::load(&root)).transpose()?;
    let host = if args.has("--ci") {
        Host::Ci { warm_cache: false }
    } else {
        Host::Lane
    };
    let bench = Bench {
        host,
        platform: run::platform(),
        cache: caller.cache(),
        tools: own.map_or_else(BTreeMap::new, |c| config::tools(&c, &root)),
        programs: Arc::clone(&caller.programs),
        checkout: selftest::checkout,
    };
    let results = selftest::run(&packs, &bench, &selftest::out_dir(&root), &mut |r| {
        show(caller, r);
    })?;
    let bad = results.iter().filter(|r| !r.problems.is_empty()).count();
    caller.say(&format!("{} gates, {bad} failed", results.len()));
    Ok(cli::exit(bad > 0))
}
