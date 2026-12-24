use crate::run::{self, RunCtx};
use crate::{Error, Result, config, packs, plan, runner};
use gatekeeper_model::{Facts, Gate, GateId, Host, PackId, Platform, Shard, Skip};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;
use std::time::SystemTime;

const WORKERS: usize = 4;

/// One gate's fixture run: how many cases it has and what went wrong.
pub struct GateResult {
    pub id: GateId,
    pub cases: usize,
    pub problems: Vec<String>,
    pub skipped: Option<Skip>,
}

/// Where fixture cases run: the host kind and platform, the tool cache, the tools the repo builds itself.
pub struct Bench {
    pub host: Host,
    pub platform: Platform,
    pub cache: PathBuf,
    pub tools: BTreeMap<String, PathBuf>,
}

/// A gate's pack `_base`, committed once: each case starts from a copy.
pub struct Base {
    dir: PathBuf,
    sha: String,
}

const GIT: [&str; 8] = [
    "-c",
    "user.name=gatekeeper",
    "-c",
    "user.email=gatekeeper@localhost",
    "-c",
    "commit.gpgsign=false",
    "-c",
    "maintenance.auto=false",
];

fn commit(dir: &Path, message: &str, how: &[&str]) -> Result<String> {
    runner::ok("git", &["add", "-A"], dir)?;
    let mut args = GIT.to_vec();
    args.extend(["commit", "-q", "--allow-empty", "-m", message]);
    args.extend(how);
    runner::ok("git", &args, dir)?;
    Ok(runner::ok("git", &["rev-parse", "HEAD"], dir)?
        .trim()
        .to_owned())
}

pub(crate) const CASE_META: [&str; 10] = [
    "body",
    "branch",
    "checks.json",
    "env",
    "expect",
    "message",
    "names",
    "passes",
    "release",
    "remove",
];

fn env(prefixes: &[String]) -> Vec<(String, String)> {
    let texts = prefixes
        .iter()
        .filter_map(|p| packs::text(&format!("{p}env")));
    let lines: Vec<String> = texts
        .flat_map(|t| t.lines().map(str::to_owned).collect::<Vec<_>>())
        .collect();
    let pairs = lines.iter().filter_map(|l| l.split_once('='));
    pairs.map(|(k, v)| (k.to_owned(), v.to_owned())).collect()
}

fn write_body(prefix: &str, (base, head): (&str, &str), path: &Path) -> Result<Option<PathBuf>> {
    let Some(body) = packs::text(&format!("{prefix}body")) else {
        return Ok(None);
    };
    fs::write(path, body.replace("{head}", head).replace("{base}", base))
        .map_err(|e| Error::at(path, e))?;
    Ok(Some(path.to_owned()))
}

fn lay_case(prefix: &str, dir: &Path) -> Result<()> {
    for (rel, bytes) in packs::under(prefix) {
        if rel == "remove" {
            for gone in String::from_utf8_lossy(bytes)
                .lines()
                .filter(|l| !l.is_empty())
            {
                let path = dir.join(gone);
                fs::remove_file(&path).map_err(|e| Error::at(&path, e))?;
            }
        } else if !CASE_META.contains(&rel) && !rel.starts_with("_base/") {
            packs::lay(&dir.join(rel), bytes)?;
        }
    }
    Ok(())
}

fn emptied(dir: &Path) -> Result<()> {
    if dir.exists() {
        fs::remove_dir_all(dir).map_err(|e| Error::at(dir, e))?;
    }
    fs::create_dir_all(dir).map_err(|e| Error::at(dir, e))
}

fn copy(from: &Path, to: &Path) -> std::io::Result<()> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let at = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy(&entry.path(), &at)?;
        } else {
            fs::copy(entry.path(), at)?;
        }
    }
    Ok(())
}

/// # Errors
pub fn pack_base(gate: &Gate, out: &Path) -> Result<Base> {
    let pack = gate.id.pack;
    let dir = case_dir(gate, "_base", out);
    emptied(&dir)?;
    packs::materialize(&format!("{pack}/fixtures/_base/"), &dir)?;
    runner::ok("git", &["init", "-q", "--template="], &dir)?;
    let sha = commit(&dir, "base", &[])?;
    Ok(Base { dir, sha })
}

fn prepare_base(gate: &Gate, case: Option<&str>, base: &Base, dir: &Path) -> Result<String> {
    emptied(dir)?;
    copy(&base.dir, dir).map_err(|e| Error::at(dir, e))?;
    let Some(case) = case else {
        return Ok(base.sha.clone());
    };
    let before = format!("{}/fixtures/{}/{case}/_base/", gate.id.pack, gate.id.name());
    if packs::under(&before).next().is_none() {
        return Ok(base.sha.clone());
    }
    packs::materialize(&before, dir)?;
    commit(dir, "base", &["--amend"])
}

fn typed<'a>(env: &'a [(String, String)], key: &str) -> &'a str {
    let last = env.iter().rev().find(|(k, _)| k == key);
    last.map_or("", |(_, v)| v.as_str())
}

fn case_dir(gate: &Gate, case: &str, out: &Path) -> PathBuf {
    out.join(gate.id.pack.as_str())
        .join(gate.id.name())
        .join(case)
}

/// # Errors
pub fn case_ctx(
    on: &Base,
    (gate, case): (&Gate, Option<&str>),
    out: &Path,
    bench: &Bench,
) -> Result<RunCtx> {
    let pack = gate.id.pack;
    let dir = case_dir(gate, case.unwrap_or("clean"), out);
    let base = prepare_base(gate, case, on, &dir)?;
    let mut head = base.clone();
    let mut prefixes = vec![format!("{pack}/fixtures/{}/", gate.id.name())];
    let mut pr_body = None;
    let mut names = None;
    let mut release = false;
    if let Some(case) = case {
        let prefix = format!("{pack}/fixtures/{}/{case}/", gate.id.name());
        lay_case(&prefix, &dir)?;
        head = commit(
            &dir,
            packs::text(&format!("{prefix}message")).unwrap_or(case),
            &[],
        )?;
        pr_body = write_body(&prefix, (&base, &head), &dir.with_extension("body"))?;
        names = packs::text(&format!("{prefix}names"));
        if let Some(branch) = packs::text(&format!("{prefix}branch")) {
            runner::ok("git", &["checkout", "-q", "-B", branch.trim()], &dir)?;
        }
        release = packs::text(&format!("{prefix}release")).is_some();
        prefixes.push(prefix);
    }
    let config = dir
        .join(config::PATH)
        .exists()
        .then(|| config::load(&dir))
        .transpose()?;
    if let Some(c) = config.as_ref().filter(|_| release) {
        let branch = format!("refs/remotes/origin/{}", c.integration);
        runner::ok("git", &["update-ref", &branch, &head], &dir)?;
    }
    let case_env = env(&prefixes);
    let set = |name: &str| Some(typed(&case_env, name).to_owned()).filter(|v| !v.is_empty());
    let given = |name: &str| match name {
        "DROVER_PRIVATE_NAMES" => names.map(str::to_owned).or_else(|| set(name)),
        "GATEKEEPER_HEAD" => set(name).or_else(|| Some(head.clone())),
        _ => set(name),
    };
    let mut cx = RunCtx::lane(&dir, &bench.cache);
    cx.facts = Facts::read(&given, SystemTime::now()).map_err(Error)?;
    cx.facts.head_ref = run::head_ref(&dir);
    cx.config = config.unwrap_or_default();
    cx.base = Some(base);
    cx.pr_body = pr_body;
    cx.env = case_env;
    cx.tools = bench.tools.clone();
    cx.platform = bench.platform;
    fs::create_dir_all(&cx.out).map_err(|e| Error::at(&cx.out, e))?;
    Ok(cx)
}

fn run_case(
    on: &Base,
    (gate, case): (&Gate, Option<&str>),
    out: &Path,
    bench: &Bench,
) -> Result<(bool, String)> {
    let cx = case_ctx(on, (gate, case), out, bench)?;
    let report = run::gate(gate, (Shard::ONE, None), &[], &cx)?;
    let log = fs::read_to_string(cx.root.join(&report.log)).unwrap_or_default();
    Ok((report.outcome.fails(), log))
}

/// # Errors
pub fn write_case(id: &str, to: &Path) -> Result<Vec<&'static str>> {
    let parts: Vec<&str> = id.split('/').collect();
    let [pack, gate, case] = parts[..] else {
        return Err(Error(format!(
            "fixture `{id}`: name it <pack>/<gate>/<case>"
        )));
    };
    let prefix = format!("{pack}/fixtures/{gate}/{case}/");
    let files: Vec<_> = packs::under(&prefix).collect();
    if case.is_empty() || case == "_base" || files.is_empty() {
        return Err(Error(format!("fixture `{id}`: no such case")));
    }
    if to.exists() {
        fs::remove_dir_all(to).map_err(|e| Error::at(to, e))?;
    }
    packs::materialize(&prefix, to)?;
    Ok(files.into_iter().map(|(rel, _)| rel).collect())
}

pub(crate) fn cases(gate: &Gate) -> BTreeSet<&'static str> {
    let prefix = format!("{}/fixtures/{}/", gate.id.pack, gate.id.name());
    packs::under(&prefix)
        .filter_map(|(rel, _)| rel.split_once('/').map(|(case, _)| case))
        .collect()
}

pub(crate) fn passes(gate: &Gate, case: &str) -> bool {
    let path = format!("{}/fixtures/{}/{case}/passes", gate.id.pack, gate.id.name());
    packs::text(&path).is_some()
}

pub(crate) fn expect(gate: &Gate, case: &str) -> String {
    let path = format!("{}/fixtures/{}/{case}/expect", gate.id.pack, gate.id.name());
    packs::text(&path).unwrap_or_default().trim().to_owned()
}

fn report_differs(gate: &Gate, case: &str, out: &Path) -> Option<String> {
    let (pack, name) = (gate.id.pack, gate.id.name());
    let want = packs::text(&format!("{pack}/fixtures/{name}/{case}/checks.json"))?;
    let dir = case_dir(gate, case, out);
    let checks = fs::read_dir(run::out_dir(&dir).join("check"));
    let got = (checks.into_iter().flatten().flatten())
        .find_map(|e| fs::read_to_string(e.path().join("checks.json")).ok());
    (got.as_deref() != Some(want)).then(|| {
        format!(
            "{case}: the check wrote another checks.json\n{}",
            got.unwrap_or_default().trim_end()
        )
    })
}

/// `f` of each item, four at a time, in the items' order.
pub fn each<T: Sync, R: Send>(items: &[T], f: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let next = AtomicUsize::new(0);
    let work = || {
        let mut done = Vec::new();
        loop {
            let at = next.fetch_add(1, Ordering::Relaxed);
            let Some(item) = items.get(at) else {
                return done;
            };
            done.push((at, f(item)));
        }
    };
    let mut all: Vec<(usize, R)> = thread::scope(|s| {
        let hands: Vec<_> = (0..WORKERS.min(items.len()))
            .map(|_| s.spawn(work))
            .collect();
        let done = hands
            .into_iter()
            .map(|h| h.join().unwrap_or_else(|p| std::panic::resume_unwind(p)));
        done.flatten().collect()
    });
    all.sort_by_key(|(at, _)| *at);
    all.into_iter().map(|(_, r)| r).collect()
}

/// # Errors
pub fn gate(gate: &Gate, out: &Path, bench: &Bench) -> Result<GateResult> {
    let cases: Vec<&str> = cases(gate).into_iter().collect();
    let mut problems = Vec::new();
    if cases.iter().all(|case| passes(gate, case)) {
        problems.push("no failing fixture case".to_owned());
    }
    let base = pack_base(gate, out)?;
    let (failed, log) = run_case(&base, (gate, None), out, bench)?;
    if failed {
        problems.push(format!("clean: failed on the base\n{}", log.trim_end()));
    }
    let runs = each(&cases, |case| {
        run_case(&base, (gate, Some(case)), out, bench)
    });
    for (case, run) in cases.iter().zip(runs) {
        let (want, run) = (expect(gate, case), run?);
        problems.extend(report_differs(gate, case, out));
        if passes(gate, case) {
            if run.0 {
                problems.push(format!(
                    "{case}: failed; it must pass\n{}",
                    run.1.trim_end()
                ));
            } else if !run.1.contains(&want) {
                problems.push(format!(
                    "{case}: passed without printing `{want}`\n{}",
                    run.1.trim_end()
                ));
            }
            continue;
        }
        match run {
            (false, _) => problems.push(format!("{case}: passed; it must fail")),
            (true, log) if want.is_empty() || !log.contains(&want) => problems.push(format!(
                "{case}: failed without printing `{want}`\n{}",
                log.trim_end()
            )),
            (true, _) => {}
        }
    }
    Ok(GateResult {
        id: gate.id.clone(),
        cases: cases.len(),
        problems,
        skipped: None,
    })
}

/// # Errors
pub fn run(
    packs: &[PackId],
    bench: &Bench,
    out: &Path,
    seen: &mut dyn FnMut(&GateResult),
) -> Result<Vec<GateResult>> {
    let mut results = Vec::new();
    for pack in packs {
        for g in packs::pack_gates(*pack)? {
            let result = match plan::ci_only(&g, bench.host) {
                Some(skip) => GateResult {
                    id: g.id.clone(),
                    cases: cases(&g).len(),
                    problems: Vec::new(),
                    skipped: Some(skip),
                },
                None => gate(&g, out, bench)?,
            };
            seen(&result);
            results.push(result);
        }
    }
    Ok(results)
}

#[must_use]
pub fn out_dir(root: &Path) -> PathBuf {
    run::out_dir(root).join("selftest")
}
