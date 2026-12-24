use super::machete::workspace;
use crate::baseline::Written;
use crate::ratchet::{folder, judge};
use crate::run::CheckCx as Cx;
use crate::{Result, arch, fs, graph};
use gatekeeper_model::{CountName, Counted};
use serde_json::Value;
use std::collections::BTreeSet;
use std::path::Path;

const HARNESS: &str = "set autotests = false in its [package] and group the tests into one harness, tests/<name>/main.rs with a module each and one [[test]] target";

fn auto_tests(dir: &Path) -> impl Iterator<Item = String> {
    let entries = std::fs::read_dir(dir.join("tests")).into_iter().flatten();
    entries.flatten().filter_map(|e| {
        let path = e.path();
        let test = if path.is_dir() {
            path.join("main.rs").is_file()
        } else {
            fs::has_ext(&path, "rs")
        };
        let stem = path.file_stem()?.to_string_lossy().into_owned();
        test.then_some(stem)
    })
}

pub(crate) fn targets(dir: &Path, manifest: &Value) -> BTreeSet<String> {
    let auto = manifest.pointer("/package/autotests");
    let auto = auto.and_then(Value::as_bool).unwrap_or(true);
    let auto = auto.then(|| auto_tests(dir)).into_iter().flatten();
    let listed = manifest.get("test").and_then(Value::as_array);
    let listed = listed.into_iter().flatten().filter_map(|t| t.get("name"));
    auto.chain(listed.filter_map(Value::as_str).map(str::to_owned))
        .collect()
}

fn lto(manifest: &Value, at: &str) -> Vec<String> {
    let each = ["dev", "test"].into_iter().filter_map(|p| {
        let value = manifest.pointer(&format!("/profile/{p}/lto"))?;
        let on = value.as_bool() == Some(true) || value.as_str().is_some_and(|s| s != "off");
        on.then(|| {
            format!(
                "{at}: [profile.{p}] lto = {value}: dev and test builds link without LTO; drop the key"
            )
        })
    });
    each.collect()
}

fn debug_off(value: &Value, line_tables: bool) -> bool {
    match value {
        Value::Bool(b) => !b,
        Value::Number(n) => n.as_i64() == Some(0),
        Value::String(s) => s == "none" || (line_tables && s == "line-tables-only"),
        _ => false,
    }
}

fn debug(manifest: &Value, at: &str) -> Vec<String> {
    let dev = "set debug = \"line-tables-only\"";
    let rules = [
        ("dev", "/dev", true, true, dev),
        (
            "dev.package.\"*\"",
            "/dev/package/*",
            false,
            true,
            "set debug = false",
        ),
        ("test", "/test", true, false, "drop the key"),
    ];
    let each = rules.into_iter().filter_map(|(table, key, lines, needed, fix)| {
        let found = match manifest.pointer(&format!("/profile{key}/debug")) {
            Some(v) if debug_off(v, lines) => return None,
            None if !needed => return None,
            Some(v) => v.to_string(),
            None => "unset".to_owned(),
        };
        Some(format!(
            "{at}: [profile.{table}] debug = {found}: dev and test builds keep line tables only and no dependency debug info; {fix}"
        ))
    });
    each.collect()
}

pub(crate) fn measure(cx: &Cx) -> Result<(Vec<Counted>, Vec<String>)> {
    let (dir, prefix) = workspace(cx);
    let (manifest, at) = (
        fs::toml(&dir.join("Cargo.toml"))?,
        fs::join(&prefix, "Cargo.toml"),
    );
    let mut out = lto(&manifest, &at);
    if cx.config.rust.full_dev_debug.is_none() {
        out.extend(debug(&manifest, &at));
    }
    let mut counts = Vec::new();
    for m in graph::cargo::read(&dir)? {
        let root = dir.join(&m.root);
        let all = targets(&root, &fs::toml(&root.join("Cargo.toml"))?);
        let own = |t: &&String| arch::any(&cx.config.rust.own_process.0, t);
        let n = all.iter().filter(|t| !own(t)).count();
        let name = CountName::build_shape(&m.name);
        if n > 1 || cx.root.join(name.dir()).is_dir() {
            counts.push(Counted {
                name,
                n: u32::try_from(n).unwrap_or(u32::MAX),
                step: 1,
                unit: "integration-test binaries",
                gate: "rust/build-shape",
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
        let (lowest, ceiling) = folder::top(cx.root, c)?;
        let found = match lowest {
            None => vec![format!("{}: {} {}, over 1", c.name, c.n, c.unit)],
            Some(_) => judge::ceiling(c, lowest),
        };
        let hint = if c.n > 4 {
            format!(": {HARNESS}")
        } else {
            String::new()
        };
        let shown = if found.is_empty() { &*hint } else { "" };
        notes.push(format!("{} {} / {ceiling}{shown}", c.name, c.n));
        out.extend(found.into_iter().map(|f| f + &hint));
    }
    if !notes.is_empty() {
        cx.say(notes.join(", "));
    }
    Ok(out)
}

/// # Errors
pub fn baseline(cx: &Cx) -> Result<Written> {
    let (counts, _) = measure(cx)?;
    let none = "no crate has more than one integration-test binary: nothing is counted";
    folder::ceilings(cx.root, cx.facts.today, &counts, none)
}
