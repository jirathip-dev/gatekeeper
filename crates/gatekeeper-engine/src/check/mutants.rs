use crate::baseline::{self, Written};
use crate::programs::{Call, Ended};
use crate::run::CheckCx as Cx;
use crate::{Error, Result, fs, runner};
use gatekeeper_model::{GateId, RustMutants};
use std::fs::File;
use std::time::Duration;

mod key;

const PINNED: &str = "27.1.0";
const OFF: &str = "off: no [rust.mutants] in .gatekeeper/config.toml";

fn probe(cx: &Cx) -> Option<String> {
    let install = format!(
        "the host's owner installs it with `cargo install cargo-mutants --locked --version {PINNED}`"
    );
    let out = cx
        .programs
        .capture("cargo", &["mutants", "--version"], (cx.root, &cx.env));
    let found = out.ok().filter(|o| o.status.success());
    let found = found.map(|o| runner::stdout(&o).trim().to_owned());
    match found {
        None => Some(format!("cargo-mutants is missing: {install}")),
        Some(v) if v == format!("cargo-mutants {PINNED}") => None,
        Some(v) => Some(format!("{v} is not the pinned {PINNED}: {install}")),
    }
}

fn mutate(cx: &Cx, m: &RustMutants) -> Result<(Option<String>, String)> {
    let out = cx.scratch.join("mutants");
    fs::fresh(&out)?;
    let at = out.to_string_lossy();
    let mut args = ["mutants", "--no-shuffle", "--output", &at]
        .map(str::to_owned)
        .to_vec();
    for path in &m.paths {
        args.extend(["--file".to_owned(), path.to_string()]);
    }
    let log = cx.scratch.join("cargo-mutants.log");
    let deadline = cx.programs.now() + Duration::from_secs(u64::from(m.cap_secs.0));
    let ended = cx.programs.start(
        &Call {
            program: "cargo",
            args: &args,
            cwd: cx.root,
            env: &cx.env,
            group: true,
        },
        &mut File::create(&log).map_err(|e| Error::at(&log, e))?,
        deadline,
    )?;
    let lists = out.join("mutants.out");
    let read = |list: &str| fs::text(&lists.join(list));
    let missed = read("missed.txt");
    Ok(match ended {
        Ended::Exit(0 | 2 | 3) => (None, missed),
        Ended::Timeout => {
            let tested = ["caught.txt", "missed.txt", "timeout.txt"].iter();
            let n: usize = tested.map(|f| read(f).lines().count()).sum();
            let cap = m.cap_secs.0;
            let finding = format!(
                "cap reached after {n} mutants in {cap} s: narrow [rust.mutants] paths or raise cap_secs"
            );
            (Some(finding), missed)
        }
        Ended::Exit(4) => (
            Some("the tests fail without mutation: fix them before mutants can be judged".into()),
            String::new(),
        ),
        Ended::Exit(code) => {
            let said = fs::text(&log);
            let end = runner::last_line(&said).unwrap_or("no output");
            let finding = format!("cargo mutants exited {code}: {end}");
            (Some(finding), String::new())
        }
    })
}

/// `[rust.mutants]` on: cargo-mutants on its paths at the pinned version, killed at `cap_secs`; each survivor is one key for the gate's list.
pub fn run(cx: &Cx) -> Result<Vec<String>> {
    let Some(m) = &cx.config.rust.mutants else {
        cx.say(OFF);
        return Ok(Vec::new());
    };
    if let Some(wrong) = probe(cx) {
        return Ok(vec![wrong]);
    }
    let (unfinished, missed) = mutate(cx, m)?;
    let keys = key::keys(&missed).unwrap_or_else(|bad| vec![bad]);
    Ok(unfinished.into_iter().chain(keys).collect())
}

/// `baseline rust/mutants`: one complete run; the list keeps the listed survivors still met and never adds one.
pub fn baseline(cx: &Cx) -> Result<Written> {
    let Some(m) = &cx.config.rust.mutants else {
        return Err(Error(format!("rust/mutants: {OFF}: nothing to list")));
    };
    let refused = |why: String| {
        Error(format!(
            "rust/mutants: the run did not finish ({why}): nothing written"
        ))
    };
    if let Some(wrong) = probe(cx) {
        return Err(refused(wrong));
    }
    let (unfinished, missed) = mutate(cx, m)?;
    if let Some(finding) = unfinished {
        return Err(refused(finding));
    }
    let now = key::keys(&missed).map_err(refused)?;
    let id = GateId::try_from("rust/mutants".to_owned())?;
    baseline::shrink(cx.root, &id, now.into_iter().collect())
}
