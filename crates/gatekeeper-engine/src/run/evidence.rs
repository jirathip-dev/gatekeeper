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
            fetch::named_in(run).any(|name| name == "kani")
                || run
                    .split_whitespace()
                    .any(|s| s.rsplit('/').next() == Some("cargo-kani"))
                || run
                    .split_whitespace()
                    .zip(run.split_whitespace().skip(1))
                    .any(|(a, b)| a.rsplit('/').next() == Some("cargo") && b == "kani")
        }
        Step::Check { .. } => false,
    })
}

fn clean_head(root: &Path) -> Option<String> {
    if !runner::ok("git", &["rev-parse", "--show-prefix"], root)
        .ok()?
        .trim()
        .is_empty()
    {
        return None;
    }
    let status = runner::ok(
        "git",
        &[
            "status",
            "--porcelain=v2",
            "--branch",
            "--untracked-files=normal",
            "--ignore-submodules=none",
        ],
        root,
    )
    .ok()?;
    let mut head = None;
    for line in status.lines() {
        if let Some(oid) = line.strip_prefix("# branch.oid ") {
            if matches!(oid.len(), 40 | 64) && oid.bytes().all(|b| b.is_ascii_hexdigit()) {
                head = Some(oid.to_owned());
            }
        } else if !line.starts_with("# ") {
            return None;
        }
    }
    head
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
    if let Some(s) = source {
        s.head = s
            .head
            .take()
            .filter(|head| clean_head(root).as_ref() == Some(head));
    }
}

pub(super) fn observe(gate: &Gate, done: &GateReport, root: &Path) -> Option<ProofRun> {
    let law = gate.law.is_some();
    let kani = kani(gate);
    if !law && !kani {
        return None;
    }
    let mut names = BTreeSet::new();
    let status = match done.outcome {
        Outcome::Off(_) => ProofStatus::Disabled,
        Outcome::Skipped(_) => ProofStatus::Skipped,
        Outcome::Cached(_) => ProofStatus::Cached,
        _ => {
            let status = if kani {
                read(&root.join(&done.log), &mut names)
            } else {
                ProofStatus::Passed
            };
            if done.outcome.fails() {
                ProofStatus::Failed
            } else if matches!(&done.cache, Some(CacheNote::Projects(p)) if p.values().any(|v| matches!(v, ProjectCache::Cached(_))))
            {
                ProofStatus::Incomplete
            } else {
                status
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
    const LIMIT: u64 = 64 * 1024 * 1024;
    if !path
        .symlink_metadata()
        .is_ok_and(|m| m.is_file() && m.len() <= LIMIT)
    {
        return ProofStatus::Incomplete;
    }
    let Ok(file) = File::open(path) else {
        return ProofStatus::Incomplete;
    };
    parse(BufReader::new(file.take(LIMIT + 1)), names)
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
    let mut verifier = false;
    let mut checking = false;
    let mut batch = 0;
    for line in log.lines() {
        let Ok(line) = line else {
            return ProofStatus::Incomplete;
        };
        let line = line.trim();
        if line.starts_with("Kani Rust Verifier ") {
            if checking || batch != 0 {
                return ProofStatus::Incomplete;
            }
            verifier = true;
        } else if let Some(raw) = line.strip_prefix("Checking harness ") {
            let Some(name) = raw.strip_suffix("...") else {
                return ProofStatus::Incomplete;
            };
            if !verifier
                || checking
                || !identifier(name)
                || names.len() >= 4096
                || !names.insert(name.to_owned())
            {
                return ProofStatus::Incomplete;
            }
            checking = true;
        } else if line.starts_with("VERIFICATION:") {
            if !checking || line != "VERIFICATION:- SUCCESSFUL" {
                return ProofStatus::Incomplete;
            }
            checking = false;
            batch += 1;
        } else if line.starts_with("Complete - ") {
            let summary = format!(
                "Complete - {batch} successfully verified harnesses, 0 failures, {batch} total."
            );
            if !verifier || checking || line != summary || (batch == 0 && !names.is_empty()) {
                return ProofStatus::Incomplete;
            }
            if batch == 0 {
                return ProofStatus::Empty;
            }
            batch = 0;
            verifier = false;
        } else if line.starts_with("Failed to match the following harness") {
            return ProofStatus::Incomplete;
        }
    }
    if names.is_empty() {
        ProofStatus::Empty
    } else if checking || batch != 0 || verifier {
        ProofStatus::Incomplete
    } else {
        ProofStatus::Verified
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const START: &str = "Kani Rust Verifier 0.68.0 (cargo plugin)\n";
    const RUN: &str = "Checking harness proofs::alpha...\nVERIFICATION:- SUCCESSFUL\n";
    const END: &str = "Complete - 1 successfully verified harnesses, 0 failures, 1 total.\n";

    fn collect(text: &str) -> (ProofStatus, Vec<String>) {
        let mut names = BTreeSet::new();
        let status = parse(text.as_bytes(), &mut names);
        (status, names.into_iter().collect())
    }

    #[test]
    fn only_complete_distinct_harnesses_count() {
        let first = format!("{START}{RUN}{END}");
        let other = RUN.replace("alpha", "beta");
        let two = END.replace('1', "2");
        for text in [
            format!("$ cargo kani\n{START}{other}{RUN}{two}"),
            format!("{first}{START}{other}{END}"),
        ] {
            assert_eq!(
                collect(&text),
                (
                    ProofStatus::Verified,
                    vec!["proofs::alpha".into(), "proofs::beta".into()]
                )
            );
        }
        for text in [
            format!("{START}{RUN}"),
            format!("{START}{RUN}{two}"),
            format!("{START}{RUN}{RUN}{two}"),
            format!("{START}Checking harness x...\n{END}"),
            format!("{first}{START}{other}"),
            format!("{first}Failed to match the following harness(es):"),
            first.replace("SUCCESSFUL", "FAILED"),
            first.replace("0 failures", "1 failures"),
            first.replace("proofs::alpha", "invalid name: do not copy"),
        ] {
            assert_eq!(collect(&text).0, ProofStatus::Incomplete, "{text}");
        }
    }

    #[test]
    fn empty_selection_and_non_identifiers_never_identify_a_proof() {
        let zero = END.replace('1', "0");
        for text in [
            String::new(),
            format!("{START}{zero}"),
            "$ cargo kani --harness missing".into(),
        ] {
            assert_eq!(collect(&text), (ProofStatus::Empty, vec![]));
        }
        for bad in [
            "",
            "path/tool",
            "a:b",
            "a::",
            "::a",
            "x --arg=value",
            "99",
            "a\nb",
            &"a".repeat(513),
        ] {
            assert!(!identifier(bad));
        }
    }
}
