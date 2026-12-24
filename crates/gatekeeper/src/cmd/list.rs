use crate::cli::{self, Args, say};
use gatekeeper_engine::cache::{self, Ident, inputs, key};
use gatekeeper_engine::{Result, config, plan};
use gatekeeper_model::{Config, Decision, Host, Plan, Planned, Shard};
use std::path::Path;
use std::process::ExitCode;

fn keys(plan: &Plan, config: &Config, root: &Path) -> Result<Vec<String>> {
    let ident = Ident::current(root, &config::tools(config, root));
    let (inputs, ws) = (inputs::read(root)?, &plan.workspace);
    let line = |shard: Shard, p: &Planned, unit: &[String]| {
        let each = cache::per_project(p, shard);
        let name = each.then(|| format!("\n    {}", unit.concat()));
        let name = name.unwrap_or_default();
        let at = (shard, unit, None);
        Ok(
            match key::keyed(&p.gate, at, &ident, (&inputs, ws), root)? {
                Ok((key, _)) => {
                    let short = key.0.get(..12).unwrap_or_default();
                    let files = inputs.of(&p.gate, unit, ws).0;
                    format!("{name}  key {short}… {files} files")
                }
                Err(why) => format!("{name}  not cached: {why}"),
            },
        )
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
pub fn run(args: &[String]) -> Result<ExitCode> {
    let args = Args::parse(args, &["--pack", "--gate"], &["--json"])?;
    let root = cli::root()?;
    let config = config::load(&root)?;
    let plan = plan::repo(&config, &root, &|_| Host::Lane, &args.filter()?)?;
    let keys = match config.cache {
        Some(_) => keys(&plan, &config, &root)?,
        None => Vec::new(),
    };
    if args.has("--json") {
        say(&serde_json::to_string_pretty(&plan)?);
        return Ok(ExitCode::SUCCESS);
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
        say(&format!(
            "{:<18} {:>4}s  {}{law}{skip}{key}",
            p.gate.id, p.gate.budget.0, p.gate.about
        ));
    }
    Ok(ExitCode::SUCCESS)
}
