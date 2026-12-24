use super::flaky::slug;
use crate::{Result, fs};
use gatekeeper_model::{Covered, Health, JobReport, Millis, Sighting};
use serde_json::json;
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::Path;

const FILE: &str = "health.json";
const FLAKY: &str = "flaky.json";

fn sightings(dir: &Path, seen: &[&Sighting]) -> Result<()> {
    let each = dir.join("flaky");
    fs::remove_dir(&each)?;
    fs::remove_file(&dir.join(FLAKY))?;
    if seen.is_empty() {
        return Ok(());
    }
    for s in seen {
        let entry = json!({"test": s.test.0, "since": s.on.to_string(), "sha": s.sha});
        let path = each.join(format!("{}.toml", slug(&s.test)));
        fs::write(&path, toml::to_string(&entry)?)?;
    }
    fs::write_json(&dir.join(FLAKY), &seen)
}

fn clock(t: Millis) -> String {
    let s = t.0 / 1000;
    format!("{}m{:02}s", s / 60, s % 60)
}

fn leg(name: &str, now: Millis, was: Option<&Millis>) -> String {
    let mut text = format!("{name} {}", clock(now));
    if let Some(&was) = was {
        write!(text, " (integration {})", clock(was)).ok();
        if now.0 * 5 > was.0 * 6 && now.0 > was.0 + 30_000 {
            write!(text, " WARN +{}%", (now.0 - was.0) * 100 / was.0.max(1)).ok();
        }
    }
    text
}

fn covered(jobs: &[JobReport], mut coverage: Vec<Covered>) -> (Vec<Covered>, Vec<String>) {
    let mut said = Vec::new();
    for g in jobs.iter().flat_map(|j| &j.gates) {
        let Some(lines) = g.coverage else { continue };
        let before = coverage.iter().position(|c| c.gate == g.id);
        let old = before.map(|i| coverage.remove(i).lines);
        let vs = old.map_or_else(
            || "no integration number".into(),
            |o| format!("integration {o} %"),
        );
        said.push(format!("{} {lines} % ({vs})", g.id));
        coverage.push(Covered {
            gate: g.id.clone(),
            lines,
        });
    }
    (coverage, said)
}

pub(crate) fn done(jobs: &[JobReport], entry: Option<&Path>, out: Option<&Path>) -> Result<String> {
    let mut legs = BTreeMap::<String, Millis>::new();
    for j in jobs {
        let took = j.setup.0 + j.gates.iter().map(|g| g.took.0).sum::<u64>();
        let slowest = legs.entry(j.leg.clone()).or_default();
        slowest.0 = slowest.0.max(took);
    }
    let was = entry.and_then(|d| fs::json::<Health>(&d.join(FILE)).ok());
    let was = was.unwrap_or_default();
    let each = legs.iter().map(|(n, t)| leg(n, *t, was.legs.get(n)));
    let each: Vec<String> = each.collect();
    let (coverage, said) = covered(jobs, was.coverage);
    let gates = jobs.iter().flat_map(|j| &j.gates);
    let seen: Vec<&Sighting> = gates.flat_map(|g| &g.flaky).collect();
    if let Some(dir) = out {
        let health = Health {
            schema: 1,
            coverage,
            legs,
        };
        fs::write_json(&dir.join(FILE), &health)?;
        sightings(dir, &seen)?;
    }
    let mut text = format!("legs: {}", each.join(" · "));
    if !said.is_empty() {
        write!(text, "\ncoverage: {}", said.join(" · ")).ok();
    }
    for s in &seen {
        let sha = s.sha.get(..7).unwrap_or(&s.sha);
        let (id, gate, n) = (&s.test, &s.gate, s.passed_on_rerun);
        let at = format!("{}/{}.toml", super::flaky::DIR, slug(id));
        write!(
            text,
            "\nflaky at {sha}: {id} in {gate} failed, then passed {n} of 2 reruns\n  list it: {at} (in the artifact gates-done, under flaky/)"
        )
        .ok();
    }
    Ok(text)
}

#[cfg(test)]
mod tests;
