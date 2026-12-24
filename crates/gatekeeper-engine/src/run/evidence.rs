use crate::{fetch, runner};
use gatekeeper_model::{
    CacheNote, Gate, GateReport, Outcome, Plan, ProjectCache, ProofRun, ProofSource, ProofStatus,
    Step, When,
};
use std::collections::BTreeSet;
use std::fs::File;
use std::io::{BufRead, BufReader, Read};
use std::path::Path;

fn kani(gate: &Gate) -> bool {
    gate.steps.iter().any(|step| match step {
        Step::Tool { tool, .. } => tool == "kani",
        Step::Run { run } => {
            let words = || run.split_whitespace();
            let named = |word: &str, name: &str| word.rsplit('/').next() == Some(name);
            fetch::named_in(run).any(|name| name == "kani")
                || words().any(|w| named(w, "cargo-kani"))
                || (words().zip(words().skip(1))).any(|(a, b)| named(a, "cargo") && b == "kani")
        }
        Step::Check { .. } => false,
    })
}

fn clean_head(root: &Path) -> Option<String> {
    let prefix = runner::git(root, &["rev-parse", "--show-prefix"]).ok()?;
    let args = "status --porcelain=v2 --branch --untracked-files=normal --ignore-submodules=none";
    let args: Vec<&str> = args.split(' ').collect();
    let status = runner::git(root, &args).ok()?;
    let clean = status.lines().all(|l| l.starts_with("# "));
    let mut lines = status.lines();
    let oid = lines.find_map(|l| l.strip_prefix("# branch.oid "))?;
    let sha = oid.bytes().all(|b| b.is_ascii_hexdigit());
    (prefix.trim().is_empty() && clean && sha).then(|| oid.to_owned())
}

pub(super) fn start(plan: &Plan, root: &Path) -> Option<ProofSource> {
    let mut gates = plan.jobs.iter().flat_map(|j| &j.gates).map(|p| &p.gate);
    gates
        .any(|g| g.law.is_some() || kani(g))
        .then(|| ProofSource {
            schema: 1,
            head: clean_head(root),
        })
}

pub(super) fn finish(source: Option<&mut ProofSource>, root: &Path) {
    if let Some(s) = source
        && s.head.is_some()
        && s.head != clean_head(root)
    {
        s.head = None;
    }
}

pub(super) fn observe(gate: &Gate, done: &GateReport, root: &Path) -> Option<ProofRun> {
    let law = gate.law.is_some();
    let kani = kani(gate);
    if !law && !kani {
        return None;
    }
    let mut names = BTreeSet::new();
    let cached = |p: &ProjectCache| matches!(p, ProjectCache::Cached(_));
    let status = match done.outcome {
        Outcome::Off(_) => ProofStatus::Disabled,
        Outcome::Skipped(_) => ProofStatus::Skipped,
        Outcome::Cached(_) => ProofStatus::Cached,
        _ => {
            let read = kani.then(|| read(&root.join(&done.log), &mut names));
            match &done.cache {
                _ if done.outcome.fails() => ProofStatus::Failed,
                Some(CacheNote::Projects(p)) if p.values().any(cached) => ProofStatus::Incomplete,
                _ => read.unwrap_or(ProofStatus::Passed),
            }
        }
    };
    Some(ProofRun {
        law,
        kani,
        nightly: gate.when == When::Nightly,
        status,
        harnesses: names.into_iter().collect(),
    })
}

fn read(path: &Path, names: &mut BTreeSet<String>) -> ProofStatus {
    const LIMIT: u64 = 1 << 26;
    let meta = path.symlink_metadata();
    let small = meta.is_ok_and(|m| m.is_file() && m.len() <= LIMIT);
    let file = small.then(|| File::open(path).ok()).flatten();
    file.map_or(ProofStatus::Incomplete, |f| {
        parse(BufReader::new(f.take(LIMIT)), names)
    })
}

fn identifier(name: &str) -> bool {
    name.len() <= 512
        && name.split("::").all(|part| {
            let mut bytes = part.bytes();
            bytes
                .next()
                .is_some_and(|b| b.is_ascii_alphabetic() || b == b'_')
                && bytes.all(|b| b.is_ascii_alphanumeric() || b == b'_')
        })
}

fn parse(log: impl BufRead, names: &mut BTreeSet<String>) -> ProofStatus {
    verified(log, names).unwrap_or(ProofStatus::Incomplete)
}

fn verified(log: impl BufRead, names: &mut BTreeSet<String>) -> Option<ProofStatus> {
    let (mut verifier, mut checking, mut batch) = (false, false, 0);
    for line in log.lines() {
        let line = line.ok()?;
        let line = line.trim();
        let in_order = if line.starts_with("Kani Rust Verifier ") {
            verifier = true;
            !checking && batch == 0
        } else if let Some(raw) = line.strip_prefix("Checking harness ") {
            let name = raw.strip_suffix("...")?;
            let next = verifier && !checking && identifier(name) && names.len() < 4096;
            checking = true;
            next && names.insert(name.to_owned())
        } else if line.starts_with("VERIFICATION:") {
            batch += 1;
            std::mem::take(&mut checking) && line == "VERIFICATION:- SUCCESSFUL"
        } else if line.starts_with("Complete - ") {
            let summary = format!(
                "Complete - {batch} successfully verified harnesses, 0 failures, {batch} total."
            );
            let ran = std::mem::take(&mut batch) > 0;
            let closes = std::mem::take(&mut verifier) && !checking && line == summary;
            if closes && !ran && names.is_empty() {
                return Some(ProofStatus::Empty);
            }
            closes && ran
        } else {
            !line.starts_with("Failed to match the following harness")
        };
        in_order.then_some(())?;
    }
    if names.is_empty() {
        return Some(ProofStatus::Empty);
    }
    (!verifier).then_some(ProofStatus::Verified)
}

#[cfg(test)]
mod tests;
