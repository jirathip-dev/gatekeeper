use crate::graph::{cargo, pnpm};
use crate::run::CheckCx as Cx;
use crate::{Error, Result, fs, runner};
use gatekeeper_model::Glob;
use serde::Deserialize;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

const LIST: &str = ".gatekeeper/deps.toml";
const GROWTH: u32 = 10;
const NPM_LOCAL: [&str; 3] = ["workspace:", "file:", "link:"];

type Names = BTreeSet<String>;
type Used = BTreeMap<&'static str, Names>;
type Counter = fn(&str) -> Result<usize>;

const LOCKS: [(&str, Counter); 3] = [
    ("Cargo.lock", cargo_lock),
    ("pnpm-lock.yaml", |text| Ok(pnpm_lock(text))),
    ("Package.resolved", swift_lock),
];

#[derive(Deserialize)]
struct List {
    growth: u32,
    #[serde(flatten)]
    kinds: BTreeMap<String, BTreeMap<String, String>>,
}

fn manifests(root: &Path, name: &str, members: &[&str]) -> Result<Vec<Value>> {
    let read = |path: &Path| match name {
        "Cargo.toml" => fs::toml(path),
        _ => fs::json(path),
    };
    let top = root.join(name);
    if !top.exists() {
        return Ok(Vec::new());
    }
    let top = read(&top)?;
    let mut all = Vec::new();
    let lists = members.iter().map(|m| fs::strings(top.pointer(m)));
    let globs = lists.flatten().map(|p| Glob::try_from(p.to_owned()));
    for glob in globs.collect::<std::result::Result<Vec<_>, _>>()? {
        let dir = glob.dir();
        let entries = std::fs::read_dir(root.join(&dir));
        for e in entries.into_iter().flatten().flatten() {
            let path = e.path().join(name);
            if glob.matches(&fs::join(&dir, &e.file_name().to_string_lossy())) && path.exists() {
                all.push(read(&path)?);
            }
        }
    }
    all.push(top);
    Ok(all)
}

fn cargo(root: &Path) -> Result<Names> {
    let (mut named, mut local) = (Names::new(), Names::new());
    for m in manifests(root, "Cargo.toml", &["/workspace/members"])? {
        let targets = m.get("target").and_then(Value::as_object);
        let scopes = targets.into_iter().flat_map(|t| t.values()).chain([&m]);
        let tables = scopes.flat_map(|s| cargo::KINDS.iter().filter_map(|k| s.get(*k)));
        let tables = tables.chain(m.pointer("/workspace/dependencies"));
        for (name, spec) in tables.filter_map(Value::as_object).flatten() {
            let to = if spec.get("path").is_some() {
                &mut local
            } else {
                &mut named
            };
            to.insert(name.clone());
        }
    }
    Ok(&named - &local)
}

fn npm(root: &Path) -> Result<Names> {
    let all = manifests(
        root,
        "package.json",
        &["/workspaces", "/workspaces/packages"],
    )?;
    let local: BTreeSet<&str> = all.iter().filter_map(|m| m.get("name")?.as_str()).collect();
    let tables = all
        .iter()
        .flat_map(|m| pnpm::KINDS.iter().filter_map(|k| m.get(*k)));
    let deps = tables.filter_map(Value::as_object).flatten();
    let deps = deps.filter(|(name, spec)| {
        let linked = |s: &str| NPM_LOCAL.iter().any(|p| s.starts_with(p));
        !spec.as_str().is_some_and(linked) && !local.contains(name.as_str())
    });
    Ok(deps.map(|(name, _)| name.clone()).collect())
}

fn swift(root: &Path) -> Result<Names> {
    let text = fs::read_opt(&root.join("Package.swift"))?.unwrap_or_default();
    let names = text.split(".package(").skip(1).filter_map(|call| {
        let call = call.split(')').next()?;
        let url = call.split_once("url:")?.1.split('"').nth(1)?;
        let name = url.trim_end_matches('/').rsplit('/').next()?;
        Some(name.trim_end_matches(".git").to_lowercase())
    });
    Ok(names.collect())
}

fn cargo_lock(text: &str) -> Result<usize> {
    let lock: Value = toml::from_str(text).map_err(|e| Error(format!("Cargo.lock: {e}")))?;
    let packages = lock.get("package").and_then(Value::as_array);
    let packages = packages.into_iter().flatten();
    Ok(packages.filter(|p| p.get("source").is_some()).count())
}

fn pnpm_lock(text: &str) -> usize {
    text.lines()
        .skip_while(|l| l.trim_end() != "packages:")
        .skip(1)
        .take_while(|l| l.is_empty() || l.starts_with(' '))
        .filter(|l| l.starts_with("  ") && !l.starts_with("   ") && l.trim_end().ends_with(':'))
        .count()
}

fn swift_lock(text: &str) -> Result<usize> {
    let lock: Value =
        serde_json::from_str(text).map_err(|e| Error(format!("Package.resolved: {e}")))?;
    let pins = lock.get("pins").or_else(|| lock.pointer("/object/pins"));
    Ok(pins.and_then(Value::as_array).map_or(0, Vec::len))
}

fn parse(text: &str) -> Result<List> {
    toml::from_str(text).map_err(|e| Error(format!("{LIST}: {e}")))
}

fn adopt(root: &Path, used: &Used) -> Result<Vec<String>> {
    let mut doc = toml::Table::new();
    doc.insert("growth".into(), GROWTH.into());
    for (kind, names) in used.iter().filter(|(_, n)| !n.is_empty()) {
        let empty = names.iter().map(|n| (n.clone(), "".into()));
        doc.insert((*kind).into(), toml::Value::Table(empty.collect()));
    }
    fs::write(&root.join(LIST), toml::to_string(&doc)?)?;
    let count: usize = used.values().map(BTreeSet::len).sum();
    Ok(vec![format!(
        "{LIST}: wrote it with an empty reason for each of the {count} direct dependencies: write each reason and commit it"
    )])
}

fn listed(list: &List, used: &Used) -> Vec<String> {
    let mut findings = Vec::new();
    for (kind, names) in used {
        let entries = list.kinds.get(*kind);
        let unlisted = names
            .iter()
            .filter(|n| !entries.is_some_and(|e| e.contains_key(*n)));
        findings.extend(unlisted.map(|name| format!(
            "{LIST}: [{kind}] {name}: unlisted direct dependency: ask the owner first, then list it with its reason"
        )));
    }
    for (kind, entries) in &list.kinds {
        let Some(names) = used.get(kind.as_str()) else {
            findings.push(format!(
                "{LIST}: [{kind}] is no ecosystem: cargo, npm or swift"
            ));
            continue;
        };
        for (name, reason) in entries {
            let why = if !names.contains(name) {
                "stale: no manifest uses it, drop the entry"
            } else if reason.trim().is_empty() {
                "empty reason: write why the repo uses it"
            } else {
                continue;
            };
            findings.push(format!("{LIST}: [{kind}] {name}: {why}"));
        }
    }
    findings
}

fn approved(line: &str) -> bool {
    let rest = line.strip_prefix('#').unwrap_or_default();
    let answer = rest.trim_start_matches(|c: char| c.is_ascii_digit());
    answer.len() < rest.len() && !answer.trim().is_empty()
}

fn growth(cx: &Cx, list: &List) -> Result<Vec<String>> {
    let integration = format!("origin/{}", cx.config.integration);
    let base = cx.base.map(|b| {
        runner::git(cx.root, &["merge-base", "HEAD", b, &integration])
            .or_else(|_| runner::git(cx.root, &["merge-base", b, "HEAD"]))
    });
    let base = base.transpose()?;
    let base = base.as_deref().map(str::trim);
    let (mut was, mut now, mut shown) = (0, 0, Vec::new());
    for (lock, count) in LOCKS {
        let head = fs::read_opt(&cx.root.join(lock))?;
        let old = base.and_then(|b| runner::show(cx.root, b, lock));
        if head.is_none() && old.is_none() {
            continue;
        }
        let count = |text: Option<String>| text.as_deref().map_or(Ok(0), count);
        let (old, new) = (count(old)?, count(head)?);
        shown.push(match base {
            Some(_) if new >= old => format!("{lock} {old} -> {new} (+{})", new - old),
            Some(_) => format!("{lock} {old} -> {new} (-{})", old - new),
            None => format!("{lock} {new}"),
        });
        (was, now) = (was + old, now + new);
    }
    if !shown.is_empty() {
        cx.say(format!("lockfiles: {}", shown.join(", ")));
    }
    let Some(base) = base else {
        return Ok(Vec::new());
    };
    let grew = now.saturating_sub(was);
    let old = runner::show(cx.root, base, LIST).and_then(|t| parse(&t).ok());
    let limit = old.map_or(list.growth, |old| old.growth.min(list.growth));
    if grew <= usize::try_from(limit).unwrap_or(usize::MAX) {
        return Ok(Vec::new());
    }
    let log = runner::git(cx.root, &["log", "--format=%B", &format!("{base}..HEAD")])?;
    let lines = log.lines().filter_map(|l| l.trim().strip_prefix("Deps:"));
    let lines: Vec<&str> = lines.map(str::trim).collect();
    if lines.iter().any(|l| approved(l)) {
        return Ok(Vec::new());
    }
    let mut findings = vec![format!(
        "lockfiles grew by {grew} packages, over the limit of {limit} in {LIST}: ask the owner, then add a commit with the line `Deps: #<issue> <the owner's answer>`"
    )];
    let unnamed = lines.iter();
    findings.extend(unnamed.map(|l| format!("`Deps: {l}` names no `#<issue>` and answer")));
    Ok(findings)
}

/// Every direct dependency is listed with a reason in `.gatekeeper/deps.toml`; the lockfiles grow by at most its `growth`.
pub fn run(cx: &Cx) -> Result<Vec<String>> {
    let used = Used::from([
        ("cargo", cargo(cx.root)?),
        ("npm", npm(cx.root)?),
        ("swift", swift(cx.root)?),
    ]);
    let Some(text) = fs::read_opt(&cx.root.join(LIST))? else {
        return adopt(cx.root, &used);
    };
    let list = parse(&text)?;
    let mut findings = listed(&list, &used);
    findings.extend(growth(cx, &list)?);
    Ok(findings)
}
