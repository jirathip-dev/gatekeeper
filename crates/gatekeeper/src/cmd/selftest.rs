use crate::cli::{self, Args, say};
use gatekeeper_engine::selftest::{self, Bench, GateResult};
use gatekeeper_engine::{Result, config, run};
use gatekeeper_model::{Host, PackId};
use std::collections::BTreeMap;
use std::process::ExitCode;

fn show(r: &GateResult) {
    if let Some(why) = r.skipped {
        say(&format!("skip  {:<18} {why}", r.id));
        return;
    }
    if r.problems.is_empty() {
        say(&format!("ok    {:<18} clean and {} cases", r.id, r.cases));
        return;
    }
    say(&format!("FAIL  {}", r.id));
    for line in r.problems.iter().flat_map(|p| p.lines()) {
        say(&format!("      {line}"));
    }
}

/// `selftest [--pack P] [--ci]`: every gate on its pack's base and on each of its cases.
pub fn run(args: &[String]) -> Result<ExitCode> {
    let args = Args::parse(args, &["--pack"], &["--ci"])?;
    let mut packs: Vec<PackId> = args.filter()?.packs.into_iter().collect();
    if packs.is_empty() {
        packs = PackId::BUILT_IN.to_vec();
    }
    let root = cli::root()?;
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
        cache: cli::cache(),
        tools: own.map_or_else(BTreeMap::new, |c| config::tools(&c, &root)),
    };
    let results = selftest::run(&packs, &bench, &selftest::out_dir(&root), &mut show)?;
    let bad = results.iter().filter(|r| !r.problems.is_empty()).count();
    say(&format!("{} gates, {bad} failed", results.len()));
    Ok(cli::exit(bad > 0))
}
