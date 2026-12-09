use super::machete::{at, workspace};
use crate::baseline::Written;
use crate::config::read_toml;
use crate::ratchet::{folder, judge};
use crate::run::CheckCx as Cx;
use crate::{Result, graph};
use gatekeeper_model::{CountName, Counted};
use std::collections::BTreeSet;
use std::fs;
use std::path::Path;
use toml::{Table, Value};

const GATE: &str = "rust/build-shape";
const HARNESS: &str = "set autotests = false in its [package] and group the tests into one harness, tests/<name>/main.rs with a module each and one [[test]] target";

fn auto_tests(dir: &Path) -> impl Iterator<Item = String> {
    let entries = fs::read_dir(dir.join("tests"))
        .into_iter()
        .flatten()
        .flatten();
    entries.filter_map(|e| {
        let path = e.path();
        let named = if path.is_dir() {
            path.join("main.rs").is_file().then(|| e.file_name())
        } else {
            let rs = path.extension().is_some_and(|x| x == "rs");
            rs.then(|| path.file_stem().unwrap_or_default().to_owned())
        };
        named.map(|n| n.to_string_lossy().into_owned())
    })
}

pub(crate) fn targets(dir: &Path, manifest: &Table) -> BTreeSet<String> {
    let auto = manifest.get("package").and_then(|p| p.get("autotests"));
    let mut names: BTreeSet<String> = if auto.and_then(Value::as_bool).unwrap_or(true) {
        auto_tests(dir).collect()
    } else {
        BTreeSet::new()
    };
    let listed = manifest.get("test").and_then(Value::as_array);
    let listed = listed.into_iter().flatten().filter_map(|t| t.get("name"));
    names.extend(listed.filter_map(Value::as_str).map(str::to_owned));
    names
}

fn lto(manifest: &Table, prefix: &str) -> Vec<String> {
    let profiles = manifest.get("profile");
    let each = ["dev", "test"].into_iter().filter_map(|p| {
        let value = profiles?.get(p)?.get("lto")?;
        let on = match value {
            Value::Boolean(b) => *b,
            Value::String(s) => s != "off",
            _ => false,
        };
        on.then(|| {
            format!(
                "{}: [profile.{p}] lto = {value}: dev and test builds link without LTO; drop the key",
                at(prefix, "Cargo.toml")
            )
        })
    });
    each.collect()
}

fn debug_off(value: &Value, line_tables: bool) -> bool {
    match value {
        Value::Boolean(b) => !b,
        Value::Integer(n) => *n == 0,
        Value::String(s) => s == "none" || (line_tables && s == "line-tables-only"),
        _ => false,
    }
}

fn debug(manifest: &Table, prefix: &str) -> Vec<String> {
    let profile = |p: &str| manifest.get("profile")?.get(p);
    let dev = profile("dev");
    let deps = dev.and_then(|d| d.get("package")?.get("*"));
    let rules = [
        (
            "[profile.dev]",
            dev,
            true,
            true,
            "set debug = \"line-tables-only\"",
        ),
        (
            "[profile.dev.package.\"*\"]",
            deps,
            false,
            true,
            "set debug = false",
        ),
        (
            "[profile.test]",
            profile("test"),
            true,
            false,
            "drop the key",
        ),
    ];
    let each = rules.into_iter().filter_map(|(table, t, lines, needed, fix)| {
        let found = t.and_then(|t| t.get("debug"));
        let found = match found {
            Some(v) if debug_off(v, lines) => return None,
            None if !needed => return None,
            Some(v) => v.to_string(),
            None => "unset".to_owned(),
        };
        Some(format!(
            "{}: {table} debug = {found}: dev and test builds keep line tables only and no dependency debug info; {fix}",
            at(prefix, "Cargo.toml")
        ))
    });
    each.collect()
}

pub(crate) fn measure(cx: &Cx) -> Result<(Vec<Counted>, Vec<String>)> {
    let (dir, prefix) = workspace(cx);
    let manifest = read_toml(&dir.join("Cargo.toml"))?;
    let mut out = lto(&manifest, &prefix);
    if cx.config.rust.full_dev_debug.is_none() {
        out.extend(debug(&manifest, &prefix));
    }
    let mut counts = Vec::new();
    for m in graph::cargo::read(&dir)? {
        let root = dir.join(&m.root);
        let all = targets(&root, &read_toml(&root.join("Cargo.toml"))?);
        let own = |t: &&String| cx.config.rust.own_process.0.iter().any(|g| g.matches(t));
        let n = all.iter().filter(|t| !own(t)).count();
        let name = CountName::build_shape(&m.name);
        if n > 1 || cx.root.join(name.dir()).is_dir() {
            counts.push(Counted {
                name,
                n: u32::try_from(n).unwrap_or(u32::MAX),
                step: 1,
                unit: "integration-test binaries",
                gate: GATE,
            });
        }
    }
    Ok((counts, out))
}

/// Each crate's integration-test binaries, but `[rust.own_process]` targets, at most 1 or under its lowest ceiling in `ci/ratchet/build-shape-<crate>.d`; no LTO in the dev or test profile; unless `[rust] full_dev_debug`, dev and test debug info at most line tables and none for dependencies.
pub fn run(cx: &Cx) -> Result<Vec<String>> {
    let (counts, mut out) = measure(cx)?;
    let mut notes = Vec::new();
    for c in &counts {
        let files = folder::read::<u32>(cx.root, &c.name.dir())?;
        let lowest = folder::lowest(&files).map(|(_, n)| *n);
        let found = match lowest {
            None => vec![format!("{}: {} {}, over 1", c.name, c.n, c.unit)],
            Some(_) => judge::ceiling(c, lowest),
        };
        let hint = (c.n > 4).then_some(HARNESS);
        let ceiling = lowest.map_or_else(|| "none".to_owned(), |n| n.to_string());
        let note = format!("{} {} / ceiling {ceiling}", c.name, c.n);
        match hint {
            Some(h) if found.is_empty() => notes.push(format!("{note}: {h}")),
            _ => notes.push(note),
        }
        out.extend(found.into_iter().map(|f| match hint {
            Some(h) => format!("{f}: {h}"),
            None => f,
        }));
    }
    if !notes.is_empty() {
        cx.note.set(notes.join(", ")).ok();
    }
    Ok(out)
}

/// # Errors
pub fn baseline(cx: &Cx) -> Result<Written> {
    let (counts, _) = measure(cx)?;
    let none = "no crate has more than one integration-test binary: nothing is counted";
    folder::ceilings(cx.root, cx.facts.today, counts, none)
}
