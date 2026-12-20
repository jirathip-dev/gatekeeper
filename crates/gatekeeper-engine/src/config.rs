use crate::{Error, Result, VERSION, packs};
use gatekeeper_model::{Config, Glob, PackId, Pin, ShrinkList};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

pub const PATH: &str = ".gatekeeper/config.toml";

/// # Errors
pub fn load(root: &Path) -> Result<Config> {
    let path = root.join(PATH);
    let text = std::fs::read_to_string(&path).map_err(|e| Error::at(&path, e))?;
    let config: Config = toml::from_str(&text).map_err(|e| Error::at(&path, e))?;
    if let Pin::Release(pin) = &config.pin {
        if pin.version != VERSION {
            return Err(Error(format!(
                "{PATH}: [pin] names {}, this gatekeeper is {VERSION}",
                pin.version
            )));
        }
        let bad = |s: &String| s.len() != 64 || !s.bytes().all(|b| b.is_ascii_hexdigit());
        if let Some((target, _)) = pin.sha256.iter().find(|(_, s)| bad(s)) {
            return Err(Error(format!("{PATH}: [pin] {target} is not a sha256")));
        }
    }
    let tables = [
        (PackId::Ts, config.ts.is_some(), "projects, install"),
        (
            PackId::Swift,
            config.swift.is_some(),
            "sources, packages or projects",
        ),
    ];
    for (pack, table, keys) in tables {
        if config.packs.contains(&pack) != table {
            return Err(Error(format!(
                "{PATH}: the {pack} pack and its [{pack}] table ({keys}) go together"
            )));
        }
    }
    if let Some(swift) = &config.swift
        && (swift.sources.is_empty() || swift.packages.is_empty() && swift.projects.is_empty())
    {
        return Err(Error(format!(
            "{PATH}: [swift] names its sources and at least one of packages or projects"
        )));
    }
    if config.tests.budget_secs.0 == 0 {
        return Err(Error(format!("{PATH}: [tests] budget_secs is at least 1")));
    }
    let outside = |g: &&Glob| {
        let g = g.to_string();
        let rust = Path::new(&g).extension().is_some_and(|x| x == "rs");
        (rust || g.ends_with('*')) && !g.split('/').any(|p| p == "tests")
    };
    if let Some(g) = config.tests.soak.iter().find(outside) {
        return Err(Error(format!(
            "{PATH}: [tests] soak `{g}` can match a Rust file outside a tests/ folder: a soak test is its own test target"
        )));
    }
    surface(&config)?;
    shrink(&config)?;
    rust(&config)?;
    if let Some(name) = config.tools.keys().find(|t| packs::tool_file(t).is_none()) {
        return Err(Error(format!("{PATH}: [tools] {name} is no pinned tool")));
    }
    Ok(config)
}

pub(crate) fn is_rel_path(s: &str) -> bool {
    !s.is_empty()
        && !s.contains('\\')
        && !s.split('/').any(|p| p.is_empty() || p == "." || p == "..")
}

fn shrink(config: &Config) -> Result<()> {
    let mut names = BTreeSet::new();
    let mut files = BTreeSet::new();
    for l in &config.shrink.list {
        check_shrink_list(l, &mut names, &mut files)?;
    }
    for c in &config.shrink.count {
        if !names.insert(c.name.to_string()) {
            return Err(Error(format!(
                "{PATH}: [shrink] `{}` is named twice: one list or count per name",
                c.name
            )));
        }
        if c.run.trim().is_empty() {
            return Err(Error(format!(
                "{PATH}: [[shrink.count]] `{}` names no command",
                c.name
            )));
        }
    }
    Ok(())
}

fn check_shrink_list(
    l: &ShrinkList,
    names: &mut BTreeSet<String>,
    files: &mut BTreeSet<String>,
) -> Result<()> {
    if !names.insert(l.name.to_string()) {
        return Err(Error(format!(
            "{PATH}: [shrink] `{}` is named twice: one list or count per name",
            l.name
        )));
    }
    if l.globs.is_empty() {
        return Err(Error(format!(
            "{PATH}: [[shrink.list]] `{}` names no glob",
            l.name
        )));
    }
    if !is_rel_path(&l.list) {
        return Err(Error(format!(
            "{PATH}: [[shrink.list]] `{}`: `{}` is not a repo-relative path",
            l.name, l.list
        )));
    }
    if crate::arch::any(&l.globs, &l.list) && !crate::arch::any(&l.exclude, &l.list) {
        return Err(Error(format!(
            "{PATH}: [[shrink.list]] `{}`: list file `{}` matches its own globs",
            l.name, l.list
        )));
    }
    if !files.insert(l.list.clone()) {
        return Err(Error(format!(
            "{PATH}: [[shrink.list]] `{}`: `{}` is already used by another list",
            l.name, l.list
        )));
    }
    Ok(())
}

fn rust(config: &Config) -> Result<()> {
    if config.rust.fuzz.as_ref().is_some_and(|f| f.cap_secs.0 == 0) {
        return Err(Error(format!("{PATH}: [rust.fuzz] cap_secs is at least 1")));
    }
    let mutants = config.rust.mutants.as_ref();
    if mutants.is_some_and(|m| m.paths.is_empty() || m.cap_secs.0 == 0) {
        return Err(Error(format!(
            "{PATH}: [rust.mutants] names its paths, and cap_secs is at least 1"
        )));
    }
    match &config.rust.proptest {
        Some(p) if p.paths.is_empty() || p.cases == 0 || p.nightly_cases == 0 => {
            Err(Error(format!(
                "{PATH}: [rust.proptest] names its paths, and cases and nightly_cases are at least 1"
            )))
        }
        _ => Ok(()),
    }
}

fn surface(config: &Config) -> Result<()> {
    let surface = &config.surface;
    if !surface.names.is_empty() && config.docs.names.is_none() {
        return Err(Error(format!(
            "{PATH}: [surface] names counts sets of the names list: it needs [docs.names]"
        )));
    }
    if let Some(set) = surface.names.iter().find(|s| surface.lines.contains_key(s)) {
        return Err(Error(format!(
            "{PATH}: [surface] `{set}` is in both names and lines: one count each"
        )));
    }
    if let Some((set, _)) = surface.lines.iter().find(|(_, g)| g.is_empty()) {
        return Err(Error(format!(
            "{PATH}: [surface.lines] `{set}` names no glob"
        )));
    }
    Ok(())
}

/// `[tools]`: the tools this repo builds itself, each at its path from the repo root.
#[must_use]
pub fn tools(config: &Config, root: &Path) -> BTreeMap<String, PathBuf> {
    let paths = config.tools.iter().map(|(t, p)| (t.clone(), root.join(p)));
    paths.collect()
}

pub(crate) fn read_toml(path: &Path) -> Result<toml::Table> {
    let text = std::fs::read_to_string(path).map_err(|e| Error::at(path, e))?;
    toml::from_str(&text).map_err(|e| Error::at(path, e))
}
