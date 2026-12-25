use crate::run::CheckCx as Cx;
use crate::{Result, fs, runner};
use gatekeeper_model::RustFuzz;
use std::path::Path;
use std::process::Output;

const NIGHTLY_INSTALL: &str = "rustup toolchain install nightly --profile minimal";
const FUZZ_INSTALL: &str = "cargo install cargo-fuzz --locked";
const KEPT: &str = "target/fuzz-crashes";
const SEED: &str = "-seed=1";
const EMPTY_MARK: &str = ".gitkeep";

fn cargo(cx: &Cx, args: &[&str]) -> Result<Output> {
    let args = [&["+nightly"], args].concat();
    cx.programs.capture("cargo", &args, (cx.root, &cx.env))
}

fn cargo_fuzz(cx: &Cx, dir: &str, on: [&str; 2], more: &[&str]) -> Result<Output> {
    let [verb, target] = on;
    let args = ["fuzz", verb, "--fuzz-dir", dir, target];
    cargo(cx, &[&args, more].concat())
}

fn tail(out: &Output) -> String {
    let err = runner::stderr(out);
    runner::last_line(&err).unwrap_or("no output").to_owned()
}

fn missing(cx: &Cx) -> Option<String> {
    let needs = [
        (&["--version"][..], "the nightly toolchain", NIGHTLY_INSTALL),
        (&["fuzz", "--version"], "cargo-fuzz", FUZZ_INSTALL),
    ];
    let works = |args: &[&str]| cargo(cx, args).is_ok_and(|o| o.status.success());
    let (_, what, install) = needs.into_iter().find(|(args, ..)| !works(args))?;
    Some(format!(
        "{what} is missing: the host's owner installs it with `{install}`"
    ))
}

fn targets(cx: &Cx, fuzz: &RustFuzz) -> Vec<String> {
    let mut names = fuzz.targets.clone();
    if names.is_empty() {
        let files = fs::files(&cx.root.join(&fuzz.dir).join("fuzz_targets"));
        let rs = files.iter().filter(|p| fs::has_ext(p, "rs"));
        let stems = rs.filter_map(|p| p.file_stem());
        names = stems.map(|s| s.to_string_lossy().into_owned()).collect();
    }
    names.sort();
    names.dedup();
    names
}

fn orphans(cx: &Cx, fuzz: &RustFuzz, targets: &[String]) -> Vec<String> {
    let crashes = format!("{}/crashes", fuzz.dir);
    let mut red = Vec::new();
    for folder in fs::dirs(&cx.root.join(&crashes)) {
        let name = folder.file_name().unwrap_or_default().to_string_lossy();
        if targets.iter().any(|t| *t == name) {
            continue;
        }
        let inputs = fs::walk(&folder, "", &|e, _| e.file_name() != EMPTY_MARK).len();
        if inputs > 0 {
            red.push(format!(
                "{crashes}/{name}/: no fuzz target is named {name}, so its committed crash inputs ({inputs}) never replay: move them to {crashes}/<target>/ under the target's new name, or delete them on purpose with the target"
            ));
        }
    }
    red
}

fn replay(cx: &Cx, fuzz: &RustFuzz, targets: &[String]) -> Result<Vec<String>> {
    let mut red = orphans(cx, fuzz, targets);
    for target in targets {
        let rel = format!("{}/crashes/{target}", fuzz.dir);
        for file in fs::files(&cx.root.join(&rel)) {
            let name = file.file_name().unwrap_or_default().to_string_lossy();
            let input = file.to_string_lossy();
            let out = cargo_fuzz(cx, &fuzz.dir, ["run", target], &[&input])?;
            if !out.status.success() {
                let end = tail(&out);
                red.push(format!("{rel}/{name}: still crashes {target}: {end}"));
            }
        }
    }
    Ok(red)
}

fn minimized(cx: &Cx, fuzz: &RustFuzz, target: &str, raw: &Path) -> Result<(String, &'static str)> {
    let name = raw.file_name().unwrap_or_default().to_string_lossy();
    let rel = format!("{KEPT}/{target}/{name}");
    let to = cx.root.join(&rel);
    fs::fresh(&cx.root.join(KEPT).join(target))?;
    let exact = format!("-exact_artifact_path={}", to.display());
    let input = raw.to_string_lossy();
    let out = cargo_fuzz(cx, &fuzz.dir, ["tmin", target], &[&input, "--", &exact])?;
    let done = out.status.success() && to.is_file();
    if !to.is_file() {
        fs::copy(raw, &to)?;
    }
    let input = if done {
        "minimized input"
    } else {
        "input not minimized by cargo fuzz tmin,"
    };
    Ok((rel, input))
}

fn fuzz_one(cx: &Cx, fuzz: &RustFuzz, target: &str) -> Result<Vec<String>> {
    let corpus = cx.scratch.join("corpus").join(target);
    let artifacts = cx.scratch.join("artifacts").join(target);
    fs::fresh(&corpus)?;
    fs::fresh(&artifacts)?;
    fs::remove_dir(&cx.root.join(KEPT))?;
    let committed = cx.root.join(&fuzz.dir).join("corpus").join(target);
    let (corpus, committed) = (corpus.to_string_lossy(), committed.to_string_lossy());
    let cap = format!("-max_total_time={}", fuzz.cap_secs.0);
    let prefix = format!("-artifact_prefix={}/", artifacts.display());
    let mut args = vec![&*corpus];
    if Path::new(committed.as_ref()).is_dir() {
        args.push(&committed);
    }
    args.extend(["--", &cap, SEED, &prefix]);
    let out = cargo_fuzz(cx, &fuzz.dir, ["run", target], &args)?;
    if out.status.success() {
        return Ok(Vec::new());
    }
    let Some(raw) = fs::files(&artifacts).into_iter().next() else {
        return Ok(vec![format!(
            "{target}: cargo fuzz run exited {} with no crash input: {}",
            out.status,
            tail(&out)
        )]);
    };
    let (rel, input) = minimized(cx, fuzz, target, &raw)?;
    Ok(vec![format!(
        "{target}: new crash, {input} kept as {rel}: commit it under {}/crashes/{target}/ with the fix",
        fuzz.dir
    )])
}

/// `[rust.fuzz]` on: every committed crash under `<dir>/crashes/<target>/` replays clean and no folder there holds inputs without a target of its name, then one target a night, picked by date over the sorted list, fuzzes `cap_secs` from its committed corpus; a new crash is minimized into `target/fuzz-crashes/<target>/`.
pub fn run(cx: &Cx) -> Result<Vec<String>> {
    let Some(fuzz) = &cx.config.rust.fuzz else {
        cx.say("off: no [rust.fuzz] in .gatekeeper/config.toml");
        return Ok(Vec::new());
    };
    if let Some(gone) = missing(cx) {
        return Ok(vec![gone]);
    }
    let targets = targets(cx, fuzz);
    let red = replay(cx, fuzz, &targets)?;
    if !red.is_empty() {
        return Ok(red);
    }
    let len = i64::try_from(targets.len()).unwrap_or(i64::MAX);
    let at = usize::try_from(cx.facts.today.days().rem_euclid(len.max(1))).unwrap_or(0);
    let Some(target) = targets.get(at) else {
        return Ok(vec![format!(
            "{}/fuzz_targets: no fuzz target, and [rust.fuzz] names none",
            fuzz.dir
        )]);
    };
    let (n, cap) = (targets.len(), fuzz.cap_secs.0);
    cx.say(format!("tonight's target {target} of {n}, {cap} s"));
    fuzz_one(cx, fuzz, target)
}
