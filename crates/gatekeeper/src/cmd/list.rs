use crate::Caller;
use crate::cli::Args;
use gatekeeper_engine::cache::{self, inputs, key};
use gatekeeper_engine::{Result, config, plan};
use gatekeeper_model::{Config, Decision, Host, Plan, Planned, Shard};

fn keys(plan: &Plan, config: &Config, caller: &Caller) -> Result<Vec<String>> {
    let (root, ws) = (&*caller.root, &plan.workspace);
    let inputs = inputs::read(root, &*caller.repo)?;
    let ident = caller.ident(config, &inputs)?;
    let on = (root, &*caller.programs);
    let line = |shard: Shard, p: &Planned, unit: &[String]| {
        let each = cache::per_project(p, shard);
        let name = each.then(|| format!("\n    {}", unit.concat()));
        let name = name.unwrap_or_default();
        let at = (shard, unit, None);
        Ok(match key::keyed(&p.gate, at, &ident, (&inputs, ws), on)? {
            Ok((key, _)) => {
                let short = key.0.get(..12).unwrap_or_default();
                let files = inputs.of(&p.gate, unit, ws).0;
                format!("{name}  key {short}… {files} files")
            }
            Err(why) => format!("{name}  not cached: {why}"),
        })
    };
    let mut keys = Vec::new();
    for job in &plan.jobs {
        for p in &job.gates {
            let units = cache::units(p, job.shard).into_iter();
            keys.push(
                units
                    .map(|u| line(job.shard, p, u))
                    .collect::<Result<_>>()?,
            );
        }
    }
    Ok(keys)
}

/// `list [--json]`: the planned gates with their budgets, and with `[cache]` each one's key or why it has none.
pub fn run(args: &[String], caller: &Caller) -> Result<u8> {
    let args = Args::parse(args, &["--pack", "--gate"], &["--json"])?;
    let root = &*caller.root;
    let config = config::load(root)?;
    let plan = plan::repo(&config, root, &|_| Host::Lane, &args.filter(caller)?)?;
    let keys = match config.cache {
        Some(_) => keys(&plan, &config, caller)?,
        None => Vec::new(),
    };
    if args.has("--json") {
        caller.say(&serde_json::to_string_pretty(&plan)?);
        return Ok(0);
    }
    let mut keys = keys.into_iter();
    for p in plan.jobs.iter().flat_map(|j| &j.gates) {
        let skip = match &p.decision {
            Decision::Run => String::new(),
            Decision::Skip(why) => format!("  (skip: {why})"),
            Decision::Off(why) => format!("  (off: {why})"),
        };
        let key = keys.next().unwrap_or_default();
        let law = if p.gate.law.is_some() { "  law" } else { "" };
        caller.say(&format!(
            "{:<18} {:>4}s  {}{law}{skip}{key}",
            p.gate.id, p.gate.budget.0, p.gate.about
        ));
    }
    Ok(0)
}
