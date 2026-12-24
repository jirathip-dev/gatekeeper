use crate::arch::any;
use crate::{Error, Result, graph, packs, refuse, scope};
use gatekeeper_model::{
    Affected, Config, Decision, Filter, Gate, GateId, Glob, Graph, Host, Job, PackId, Plan,
    Planned, Platform, Shard, Skip, Trigger, When, Workspace, is_name,
};
use std::collections::{BTreeMap, BTreeSet};
use std::num::NonZeroU32;
use std::path::Path;

fn selected(gate: &Gate, graph: &Graph, affected: Option<&Affected>) -> Vec<String> {
    let roots: Vec<&String> = match affected {
        Some(Affected::Projects(hit)) => hit.iter().collect(),
        _ => graph.projects.keys().collect(),
    };
    let matched = roots.into_iter();
    let matched = matched.filter(|root| any(&gate.projects, root));
    matched.cloned().collect()
}

const IGNORED_ONLY: [&str; 4] = ["docs", "hygiene", "pr-body", "rules"];

fn ignored_only(gate: &Gate, cx: &Scoped) -> bool {
    let Some(Affected::Projects(hit)) = cx.affected else {
        return false;
    };
    let Trigger::Change(files) = &cx.filter.trigger else {
        return false;
    };
    let mut files = files.iter();
    let core = gate.id.pack == PackId::Core;
    let cheap = IGNORED_ONLY.contains(&gate.id.name())
        || gate.id.name() == "actionlint"
            && files.any(|f| f.path.starts_with(".github/workflows/"));
    hit.is_empty() && !(core && cheap)
}

fn decide(gate: &Gate, host: Host, cx: &Scoped, at: (Option<&Affected>, &[String])) -> Decision {
    let (affected, projects) = at;
    let filter = cx.filter;
    let everywhere = matches!(affected, Some(Affected::All(_)));
    let unread = match &filter.trigger {
        Trigger::Change(files) => {
            !gate.paths.is_empty() && !files.iter().any(|f| gate.reads(&f.path))
        }
        Trigger::Everything(_) => false,
    };
    let off_day = gate.weekday.filter(|day| {
        filter.gate.is_none() && filter.today.is_some_and(|today| today.weekday() != *day)
    });
    let nightly = (gate.when == When::Nightly, filter.when == When::Nightly);
    let none_affected = !gate.projects.is_empty() && affected.is_some() && projects.is_empty();
    let skip = (nightly == (true, false)).then_some(Skip::Nightly);
    let skip = skip
        .or((nightly == (false, true)).then_some(Skip::NotNightly))
        .or(off_day.map(Skip::NotItsDay))
        .or((ignored_only(gate, cx) && !everywhere).then_some(Skip::IgnoredOnly))
        .or((unread && gate.projects.is_empty()).then_some(Skip::OutOfScope))
        .or(none_affected.then_some(Skip::NoAffectedProject))
        .or(ci_only(gate, host));
    skip.map_or(Decision::Run, Decision::Skip)
}

/// `Skip::CiOnly` when the gate needs a capability only CI has and this is a lane's host.
#[must_use]
pub fn ci_only(gate: &Gate, host: Host) -> Option<Skip> {
    let need = gate.needs.iter().find(|c| c.ci_only()).copied();
    need.filter(|_| host == Host::Lane).map(Skip::CiOnly)
}

fn check_legs(config: &Config, gates: &[Gate]) -> Result<()> {
    for (name, leg) in &config.legs {
        let bad = !is_name(name) || PackId::parse(name).is_some();
        refuse(bad.then_some(name), |name| {
            format!(
                "[legs.{name}]: a leg is named with lowercase letters, digits and dashes, and not after a pack"
            )
        })?;
        let loose = leg.after.as_ref().filter(|after| {
            let chained = config.legs.get(*after).is_some_and(|l| l.after.is_some());
            chained || !gates.iter().any(|g| g.leg == **after)
        });
        refuse(loose, |after| {
            format!(
                "[legs.{name}] after = `{after}`: name a leg with gates that itself runs after none"
            )
        })?;
    }
    gates.iter().try_for_each(|gate| {
        let (id, leg) = (&gate.id, &gate.leg);
        let unnamed = *leg != id.pack.to_string() && !config.legs.contains_key(leg);
        refuse(unnamed.then_some(leg), |leg| {
            format!("{id}: leg `{leg}` has no [legs.{leg}] in the config")
        })?;
        let bare = gate.select.is_some() && (config.ts.is_none() || config.scope.is_none());
        refuse(bare.then_some(id), |id| {
            format!("{id}: [select] needs [ts] and [scope] graphs in the config")
        })
    })
}

struct Scoped<'a> {
    hosts: &'a dyn Fn(Platform) -> Host,
    graph: &'a Graph,
    filter: &'a Filter,
    affected: Option<&'a Affected>,
    ignore: Option<&'a [Glob]>,
}

impl Scoped<'_> {
    fn affected_by(&self, gate: &Gate) -> Option<Affected> {
        if gate.projects.is_empty() {
            return self.affected.cloned();
        }
        let ignore = self.ignore?;
        let widens = |f: &str| gate.widens(f, ignore);
        Some(scope::affected(self.graph, &self.filter.trigger, widens))
    }
}

fn leg_jobs(config: &Config, leg: &str, gates: Vec<Gate>, cx: &Scoped) -> Result<Vec<Job>> {
    let configured = config.legs.get(leg);
    let first = gates.first().map_or(Platform::Linux, |g| g.platform);
    let platform = configured.map_or(first, |l| l.platform);
    let host = (cx.hosts)(platform);
    let of = gates.iter().map(|g| g.shards.0).max();
    let of = of.unwrap_or(NonZeroU32::MIN);
    let uneven = |g: &&Gate| ![NonZeroU32::MIN, of].contains(&g.shards.0);
    refuse(gates.iter().find(uneven), |g| {
        format!(
            "{}: leg `{leg}` splits into {of} shards; each of its gates splits into 1 or {of}",
            g.id
        )
    })?;
    let mut setup: BTreeSet<_> = configured.map_or_else(BTreeSet::new, |l| l.setup.clone());
    setup.extend(gates.iter().flat_map(|g| g.setup.iter().copied()));
    let planned: Vec<Planned> = gates
        .into_iter()
        .map(|gate| {
            let affected = cx.affected_by(&gate);
            let projects = selected(&gate, cx.graph, affected.as_ref());
            let decision = match config.off.get(&gate.id) {
                Some(why) => Decision::Off(why.clone()),
                None => decide(&gate, host, cx, (affected.as_ref(), &projects)),
            };
            Planned {
                gate,
                decision,
                projects,
            }
        })
        .collect();
    let shards = (1..=of.get()).filter_map(NonZeroU32::new);
    Ok(shards
        .map(|index| Job {
            leg: leg.to_owned(),
            shard: Shard { index, of },
            after: configured.and_then(|l| l.after.clone()),
            platform,
            setup: setup.clone(),
            gates: planned
                .iter()
                .filter(|p| index == NonZeroU32::MIN || p.gate.shards.0 == of)
                .cloned()
                .collect(),
        })
        .collect())
}

fn check_off(config: &Config, gates: &[Gate]) -> Result<()> {
    config.off.iter().try_for_each(|(id, why)| {
        refuse(why.trim().is_empty().then_some(id), |id| {
            format!("[off] `{id}` needs a reason")
        })?;
        let pin = id.pack == PackId::Core && id.name() == "pin";
        refuse(pin.then_some(id), |id| {
            format!("[off] `{id}` guards the pin and stays on")
        })?;
        refuse(Some(id).filter(|id| !has(gates, id)), |id| {
            format!("[off] names `{id}`, which no configured pack has")
        })
    })
}

fn has(gates: &[Gate], id: &GateId) -> bool {
    gates.iter().any(|g| g.id == *id)
}

fn check_filter(filter: &Filter, gates: &[Gate]) -> Result<()> {
    let mut packs = filter.packs.iter();
    let absent = packs.find(|p| !gates.iter().any(|g| g.id.pack == **p));
    refuse(absent, |p| {
        format!("--pack {p}: not a configured pack with gates")
    })?;
    let gate = filter.gate.as_ref().filter(|id| !has(gates, id));
    refuse(gate, |id| format!("--gate {id}: no such gate"))?;
    let leg = filter.leg.as_ref();
    let leg = leg.filter(|l| !gates.iter().any(|g| g.leg == **l));
    refuse(leg, |leg| format!("--leg {leg}: no gate runs in it"))
}

/// # Errors
pub fn plan(
    config: &Config,
    mut gates: Vec<Gate>,
    hosts: &dyn Fn(Platform) -> Host,
    graph: &Graph,
    filter: &Filter,
) -> Result<Plan> {
    for (id, secs) in &config.budgets {
        let gate = gates.iter_mut().find(|g| g.id == *id).ok_or_else(|| {
            Error(format!(
                "[budgets] names `{id}`, which no configured pack has"
            ))
        })?;
        gate.budget = *secs;
    }
    check_off(config, &gates)?;
    check_legs(config, &gates)?;
    check_filter(filter, &gates)?;
    let chosen = |g: &Gate| {
        (filter.packs.is_empty() || filter.packs.contains(&g.id.pack))
            && filter.gate.as_ref().is_none_or(|id| *id == g.id)
            && filter.leg.as_ref().is_none_or(|l| *l == g.leg)
    };
    let mut legs: BTreeMap<String, Vec<Gate>> = BTreeMap::new();
    for gate in gates.into_iter().filter(chosen) {
        legs.entry(gate.leg.clone()).or_default().push(gate);
    }
    let ignore = config.scope.as_ref().map(|s| s.ignore.clone());
    let outside = |f: &str| !any(ignore.as_deref().unwrap_or_default(), f);
    let affected = (ignore.as_ref()).map(|_| scope::affected(graph, &filter.trigger, outside));
    let cx = Scoped {
        hosts,
        graph,
        filter,
        affected: affected.as_ref(),
        ignore: ignore.as_deref(),
    };
    let mut jobs = Vec::new();
    for (leg, gates) in legs {
        jobs.extend(leg_jobs(config, &leg, gates, &cx)?);
    }
    if let Some(shard) = filter.shard {
        refuse(jobs.iter().find(|j| j.shard.of != shard.of), |job| {
            let (leg, of) = (&job.leg, job.shard.of);
            format!("--shard {shard}: leg {leg} splits into {of} here")
        })?;
        jobs.retain(|j| j.shard == shard);
    }
    jobs.sort_by_key(|j| j.after.is_some());
    let (graph, ignore) = (graph.clone(), ignore.unwrap_or_default());
    let workspace = Workspace { graph, ignore };
    Ok(Plan {
        affected,
        workspace,
        trigger: filter.trigger.clone(),
        jobs,
    })
}

/// # Errors
pub fn repo(
    config: &Config,
    root: &Path,
    hosts: &dyn Fn(Platform) -> Host,
    filter: &Filter,
) -> Result<Plan> {
    let gates = packs::configured(config, root)?;
    let graph = match &config.scope {
        Some(s) => graph::read(root, &s.graphs)?,
        None => Graph::default(),
    };
    plan(config, gates, hosts, &graph, filter)
}

#[cfg(kani)]
#[path = "../tests/proofs/plan.rs"]
mod proofs;

#[cfg(test)]
#[path = "../tests/props/plan.rs"]
mod props;
