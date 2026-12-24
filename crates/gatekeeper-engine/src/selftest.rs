use crate::run::{self, RunCtx};
use crate::{Error, Result, config, fs, packs, plan, runner};
use gatekeeper_model::{Facts, Gate, GateId, Host, PackId, Platform, Shard, Skip};
use std::collections::{BTreeMap, BTreeSet};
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
    runner::git(dir, &["add", "-A"])?;
    let mut args = GIT.to_vec();
    args.extend(["commit", "-q", "--allow-empty", "-m", message]);
    args.extend(how);
    runner::git(dir, &args)?;
    Ok(runner::git(dir, &["rev-parse", "HEAD"])?.trim().to_owned())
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
    let files = prefixes.iter();
    let files = files.filter_map(|p| packs::text(&format!("{p}env")));
    let pairs = files.flat_map(str::lines).filter_map(|l| l.split_once('='));
    pairs.map(|(k, v)| (k.to_owned(), v.to_owned())).collect()
}

fn write_body(prefix: &str, (base, head): (&str, &str), path: &Path) -> Result<Option<PathBuf>> {
    let Some(body) = packs::text(&format!("{prefix}body")) else {
        return Ok(None);
    };
    fs::write(path, body.replace("{head}", head).replace("{base}", base))?;
    Ok(Some(path.to_owned()))
}

fn lay_case(prefix: &str, dir: &Path) -> Result<()> {
    for (rel, bytes) in packs::under(prefix) {
        if rel == "remove" {
            let gone = String::from_utf8_lossy(bytes);
            for path in gone.lines().filter(|l| !l.is_empty()) {
                let path = dir.join(path);
                std::fs::remove_file(&path).map_err(|e| Error::at(&path, e))?;
            }
        } else if !CASE_META.contains(&rel) && !rel.starts_with("_base/") {
            packs::lay(&dir.join(rel), bytes)?;
        }
    }
    Ok(())
}

/// # Errors
pub fn pack_base(gate: &Gate, out: &Path) -> Result<Base> {
    let dir = case_dir(gate, "_base", out);
    fs::fresh(&dir)?;
    packs::materialize(&format!("{}/fixtures/_base/", gate.id.pack), &dir)?;
    runner::git(&dir, &["init", "-q", "--template="])?;
    let sha = commit(&dir, "base", &[])?;
    Ok(Base { dir, sha })
}

fn prepare_base(gate: &Gate, case: Option<&str>, base: &Base, dir: &Path) -> Result<String> {
    fs::fresh(dir)?;
    for rel in fs::walk(&base.dir, "", &|_, _| true) {
        fs::copy(&base.dir.join(&rel), &dir.join(&rel))?;
    }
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
    let dir = out.join(gate.id.pack.as_str());
    dir.join(gate.id.name()).join(case)
}

fn meta(gate: &Gate, case: &str, file: &str) -> Option<&'static str> {
    let (pack, name) = (gate.id.pack, gate.id.name());
    packs::text(&format!("{pack}/fixtures/{name}/{case}/{file}"))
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
        head = commit(&dir, meta(gate, case, "message").unwrap_or(case), &[])?;
        pr_body = write_body(&prefix, (&base, &head), &dir.with_extension("body"))?;
        names = meta(gate, case, "names");
        if let Some(branch) = meta(gate, case, "branch") {
            runner::git(&dir, &["checkout", "-q", "-B", branch.trim()])?;
        }
        release = meta(gate, case, "release").is_some();
        prefixes.push(prefix);
    }
    let config = dir.join(config::PATH).exists();
    let config = config.then(|| config::load(&dir)).transpose()?;
    if let Some(c) = config.as_ref().filter(|_| release) {
        let branch = format!("refs/remotes/origin/{}", c.integration);
        runner::git(&dir, &["update-ref", &branch, &head])?;
    }
    let case_env = env(&prefixes);
    let set = |name: &str| Some(typed(&case_env, name).to_owned()).filter(|v| !v.is_empty());
    let given = |name: &str| match name {
        "DROVER_PRIVATE_NAMES" => names.map(str::to_owned).or_else(|| set(name)),
        "GATEKEEPER_HEAD" => set(name).or_else(|| Some(head.clone())),
        _ => set(name),
    };
    let mut cx = RunCtx::lane(&dir, &bench.cache);
    cx.facts = Facts::read(&given, SystemTime::now())?;
    cx.facts.head_ref = run::head_ref(&dir);
    cx.config = config.unwrap_or_default();
    cx.base = Some(base);
    cx.pr_body = pr_body;
    cx.env = case_env;
    cx.tools = bench.tools.clone();
    cx.platform = bench.platform;
    fs::dir(&cx.out)?;
    Ok(cx)
}

fn run_case(
    on: &Base,
    of: (&Gate, Option<&str>),
    out: &Path,
    bench: &Bench,
) -> Result<(bool, String)> {
    let cx = case_ctx(on, of, out, bench)?;
    let report = run::gate(of.0, (Shard::ONE, None), &[], &cx)?;
    let log = fs::text(&cx.root.join(&report.log));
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
    fs::remove_dir(to)?;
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
    meta(gate, case, "passes").is_some()
}

pub(crate) fn expect(gate: &Gate, case: &str) -> String {
    let want = meta(gate, case, "expect").unwrap_or_default();
    want.trim().to_owned()
}

fn report_differs(gate: &Gate, case: &str, out: &Path) -> Option<String> {
    let want = meta(gate, case, "checks.json")?;
    let checks = run::out_dir(&case_dir(gate, case, out)).join("check");
    let checks = std::fs::read_dir(checks).into_iter().flatten().flatten();
    let mut reports = checks.map(|e| e.path().join("checks.json"));
    let got = reports.find(|p| p.is_file()).map(|p| fs::text(&p));
    let got = got.unwrap_or_default();
    (got != want).then(|| {
        let got = got.trim_end();
        format!("{case}: the check wrote another checks.json\n{got}")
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
        let (want, (failed, log)) = (expect(gate, case), run?);
        problems.extend(report_differs(gate, case, out));
        let (said, log) = (log.contains(&want), log.trim_end());
        problems.extend(match (passes(gate, case), failed) {
            (true, true) => Some(format!("{case}: failed; it must pass\n{log}")),
            (true, false) if !said => {
                Some(format!("{case}: passed without printing `{want}`\n{log}"))
            }
            (false, false) => Some(format!("{case}: passed; it must fail")),
            (false, true) if want.is_empty() || !said => {
                Some(format!("{case}: failed without printing `{want}`\n{log}"))
            }
            _ => None,
        });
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
