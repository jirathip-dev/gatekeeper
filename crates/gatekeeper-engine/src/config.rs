use crate::arch::any;
use crate::{Error, Result, VERSION, fs, packs};
use gatekeeper_model::{Config, Glob, PackId, Pin};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

pub const PATH: &str = ".gatekeeper/config.toml";

fn refuse<T>(bad: Option<T>, why: impl FnOnce(T) -> String) -> Result<()> {
    crate::refuse(bad, |bad| format!("{PATH}: {}", why(bad)))
}

fn when(bad: bool, why: &str) -> Result<()> {
    refuse(bad.then_some(why), str::to_owned)
}

/// # Errors
pub fn load(root: &Path) -> Result<Config> {
    let path = root.join(PATH);
    let config: Config = toml::from_str(&fs::read(&path)?).map_err(|e| Error::at(&path, e))?;
    if let Pin::Release(pin) = &config.pin {
        let other = Some(&pin.version).filter(|v| *v != VERSION);
        refuse(other, |v| {
            format!("[pin] names {v}, this gatekeeper is {VERSION}")
        })?;
        let bad = |s: &String| s.len() != 64 || !s.bytes().all(|b| b.is_ascii_hexdigit());
        let bad = pin.sha256.iter().find(|(_, s)| bad(s));
        refuse(bad, |(target, _)| format!("[pin] {target} is not a sha256"))?;
    }
    let swift = config.swift.as_ref();
    let tables = [
        (PackId::Ts, config.ts.is_some(), "projects, install"),
        (
            PackId::Swift,
            swift.is_some(),
            "sources, packages or projects",
        ),
    ];
    let torn = tables.iter();
    let mut torn = torn.filter(|(pack, table, _)| config.packs.contains(pack) != *table);
    refuse(torn.next(), |(pack, _, keys)| {
        format!("the {pack} pack and its [{pack}] table ({keys}) go together")
    })?;
    when(
        swift.is_some_and(|s| {
            s.sources.is_empty() || s.packages.is_empty() && s.projects.is_empty()
        }),
        "[swift] names its sources and at least one of packages or projects",
    )?;
    when(
        config.tests.budget_secs.0 == 0,
        "[tests] budget_secs is at least 1",
    )?;
    let outside = |g: &&Glob| {
        let g = g.to_string();
        let rust = fs::has_ext(Path::new(&g), "rs");
        (rust || g.ends_with('*')) && !g.split('/').any(|p| p == "tests")
    };
    refuse(config.tests.soak.iter().find(outside), |g| {
        format!(
            "[tests] soak `{g}` can match a Rust file outside a tests/ folder: a soak test is its own test target"
        )
    })?;
    surface(&config)?;
    shrink(&config)?;
    rust(&config)?;
    let unpinned = config.tools.keys().find(|t| packs::tool_file(t).is_none());
    refuse(unpinned, |name| format!("[tools] {name} is no pinned tool"))?;
    Ok(config)
}

pub(crate) fn is_rel_path(s: &str) -> bool {
    !s.is_empty()
        && !s.contains('\\')
        && !s.split('/').any(|p| p.is_empty() || p == "." || p == "..")
}

fn shrink(config: &Config) -> Result<()> {
    let (mut names, mut files) = (BTreeSet::new(), BTreeSet::new());
    let mut twice = |name: String| {
        refuse((!names.insert(name.clone())).then_some(name), |n| {
            format!("[shrink] `{n}` is named twice: one list or count per name")
        })
    };
    for l in &config.shrink.list {
        twice(l.name.to_string())?;
        let (at, list) = (format!("[[shrink.list]] `{}`", l.name), &l.list);
        when(l.globs.is_empty(), &format!("{at} names no glob"))?;
        when(
            !is_rel_path(list),
            &format!("{at}: `{list}` is not a repo-relative path"),
        )?;
        when(
            any(&l.globs, list) && !any(&l.exclude, list),
            &format!("{at}: list file `{list}` matches its own globs"),
        )?;
        when(
            !files.insert(list),
            &format!("{at}: `{list}` is already used by another list"),
        )?;
    }
    for c in &config.shrink.count {
        twice(c.name.to_string())?;
        let why = format!("[[shrink.count]] `{}` names no command", c.name);
        when(c.run.trim().is_empty(), &why)?;
    }
    Ok(())
}

fn rust(config: &Config) -> Result<()> {
    let rust = &config.rust;
    when(
        rust.fuzz.as_ref().is_some_and(|f| f.cap_secs.0 == 0),
        "[rust.fuzz] cap_secs is at least 1",
    )?;
    let mutants = rust.mutants.as_ref();
    when(
        mutants.is_some_and(|m| m.paths.is_empty() || m.cap_secs.0 == 0),
        "[rust.mutants] names its paths, and cap_secs is at least 1",
    )?;
    let proptest = rust.proptest.as_ref();
    when(
        proptest.is_some_and(|p| p.paths.is_empty() || p.cases == 0 || p.nightly_cases == 0),
        "[rust.proptest] names its paths, and cases and nightly_cases are at least 1",
    )
}

fn surface(config: &Config) -> Result<()> {
    let surface = &config.surface;
    when(
        !surface.names.is_empty() && config.docs.names.is_none(),
        "[surface] names counts sets of the names list: it needs [docs.names]",
    )?;
    let both = surface.names.iter().find(|s| surface.lines.contains_key(s));
    refuse(both, |set| {
        format!("[surface] `{set}` is in both names and lines: one count each")
    })?;
    let empty = surface.lines.iter().find(|(_, g)| g.is_empty());
    refuse(empty, |(set, _)| {
        format!("[surface.lines] `{set}` names no glob")
    })
}

/// `[tools]`: the tools this repo builds itself, each at its path from the repo root.
#[must_use]
pub fn tools(config: &Config, root: &Path) -> BTreeMap<String, PathBuf> {
    let paths = config.tools.iter().map(|(t, p)| (t.clone(), root.join(p)));
    paths.collect()
}
