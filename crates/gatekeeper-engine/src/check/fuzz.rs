use crate::run::CheckCx as Cx;
use crate::{Error, Result, runner};
use gatekeeper_model::RustFuzz;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Output;

const NIGHTLY_INSTALL: &str = "rustup toolchain install nightly --profile minimal";
const FUZZ_INSTALL: &str = "cargo install cargo-fuzz --locked";
const KEPT: &str = "target/fuzz-crashes";
const SEED: &str = "-seed=1";

fn cargo(cx: &Cx, args: &[&str]) -> Result<Output> {
    let mut all = vec!["+nightly"];
    all.extend_from_slice(args);
    runner::capture_with("cargo", &all, cx.root, &cx.env)
}

fn tail(out: &Output) -> String {
    let err = String::from_utf8_lossy(&out.stderr);
    let last = err.lines().rev().find(|l| !l.trim().is_empty());
    last.unwrap_or("no output").trim().to_owned()
}

fn missing(cx: &Cx) -> Option<String> {
    let works = |args: &[&str]| cargo(cx, args).is_ok_and(|o| o.status.success());
    if !works(&["--version"]) {
        return Some(format!(
            "the nightly toolchain is missing: the host's owner installs it with `{NIGHTLY_INSTALL}`"
        ));
    }
    if !works(&["fuzz", "--version"]) {
        return Some(format!(
            "cargo-fuzz is missing: the host's owner installs it with `{FUZZ_INSTALL}`"
        ));
    }
    None
}

fn files(dir: &Path) -> Result<Vec<PathBuf>> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Ok(Vec::new());
    };
    let mut found = Vec::new();
    for entry in entries {
        let path = entry.map_err(|e| Error::at(dir, e))?.path();
        if path.is_file() {
            found.push(path);
        }
    }
    found.sort();
    Ok(found)
}

fn targets(cx: &Cx, fuzz: &RustFuzz) -> Result<Vec<String>> {
    let mut names = fuzz.targets.clone();
    if names.is_empty() {
        let rs = files(&cx.root.join(&fuzz.dir).join("fuzz_targets"))?;
        let stems = rs
            .iter()
            .filter(|p| p.extension().is_some_and(|x| x == "rs"));
        names = stems
            .filter_map(|p| Some(p.file_stem()?.to_string_lossy().into_owned()))
            .collect();
    }
    names.sort();
    names.dedup();
    Ok(names)
}

fn replay(cx: &Cx, fuzz: &RustFuzz, targets: &[String]) -> Result<Vec<String>> {
    let mut red = Vec::new();
    for target in targets {
        let rel = format!("{}/crashes/{target}", fuzz.dir);
        for file in files(&cx.root.join(&rel))? {
            let name = file.file_name().unwrap_or_default().to_string_lossy();
            let input = file.to_string_lossy();
            let out = cargo(
                cx,
                &["fuzz", "run", "--fuzz-dir", &fuzz.dir, target, &input],
            )?;
            if !out.status.success() {
                red.push(format!(
                    "{rel}/{name}: still crashes {target}: {}",
                    tail(&out)
                ));
            }
        }
    }
    Ok(red)
}

fn fresh(dir: &Path) -> Result<()> {
    if dir.exists() {
        fs::remove_dir_all(dir).map_err(|e| Error::at(dir, e))?;
    }
    fs::create_dir_all(dir).map_err(|e| Error::at(dir, e))
}

fn minimized(cx: &Cx, fuzz: &RustFuzz, target: &str, raw: &Path) -> Result<(String, &'static str)> {
    let name = raw.file_name().unwrap_or_default().to_string_lossy();
    let rel = format!("{KEPT}/{target}/{name}");
    let to = cx.root.join(&rel);
    fresh(&cx.root.join(KEPT).join(target))?;
    let exact = format!("-exact_artifact_path={}", to.display());
    let input = raw.to_string_lossy();
    let args = [
        "fuzz",
        "tmin",
        "--fuzz-dir",
        &fuzz.dir,
        target,
        &input,
        "--",
        &exact,
    ];
    let done = cargo(cx, &args)?.status.success() && to.is_file();
    if !to.is_file() {
        fs::copy(raw, &to).map_err(|e| Error::at(raw, e))?;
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
    fresh(&corpus)?;
    fresh(&artifacts)?;
    let kept = cx.root.join(KEPT);
    if kept.exists() {
        fs::remove_dir_all(&kept).map_err(|e| Error::at(&kept, e))?;
    }
    let committed = cx.root.join(&fuzz.dir).join("corpus").join(target);
    let (corpus, committed) = (corpus.to_string_lossy(), committed.to_string_lossy());
    let cap = format!("-max_total_time={}", fuzz.cap_secs.0);
    let prefix = format!("-artifact_prefix={}/", artifacts.display());
    let mut args = vec!["fuzz", "run", "--fuzz-dir", &fuzz.dir, target, &corpus];
    if Path::new(committed.as_ref()).is_dir() {
        args.push(&committed);
    }
    args.extend(["--", &cap, SEED, &prefix]);
    let out = cargo(cx, &args)?;
    if out.status.success() {
        return Ok(Vec::new());
    }
    let Some(raw) = files(&artifacts)?.into_iter().next() else {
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

/// `[rust.fuzz]` on: every committed crash under `<dir>/crashes/<target>/` replays clean, then one target a night, picked by date over the sorted list, fuzzes `cap_secs` from its committed corpus; a new crash is minimized into `target/fuzz-crashes/<target>/`.
pub fn run(cx: &Cx) -> Result<Vec<String>> {
    let Some(fuzz) = &cx.config.rust.fuzz else {
        cx.note
            .set("off: no [rust.fuzz] in .gatekeeper/config.toml".into())
            .ok();
        return Ok(Vec::new());
    };
    if let Some(gone) = missing(cx) {
        return Ok(vec![gone]);
    }
    let targets = targets(cx, fuzz)?;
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
    cx.note
        .set(format!(
            "tonight's target {target} of {}, {} s",
            targets.len(),
            fuzz.cap_secs.0
        ))
        .ok();
    fuzz_one(cx, fuzz, target)
}
