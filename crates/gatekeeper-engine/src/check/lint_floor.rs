use crate::config::PATH;
use crate::graph::cargo;
use crate::run::CheckCx as Cx;
use crate::{Result, fs, packs};
use serde_json::{Value, json};
use std::path::Path;

fn level(v: &Value) -> Option<&str> {
    v.as_str().or_else(|| v.get("level")?.as_str())
}

fn rank(level: &str) -> u8 {
    match level {
        "warn" => 1,
        "deny" => 2,
        "forbid" => 3,
        _ => 0,
    }
}

fn under(floor: &Value, lints: &Value, at: &str) -> Vec<String> {
    let mut findings = Vec::new();
    let groups = floor.as_object().into_iter().flatten();
    for (group, wanted) in groups.filter_map(|(g, t)| Some((g, t.as_object()?))) {
        for (lint, want) in wanted.iter().filter_map(|(l, v)| Some((l, v.as_str()?))) {
            let has = lints.get(group).and_then(|g| g.get(lint)).and_then(level);
            findings.extend(match has {
                None => Some(format!(
                    "{at}.{group}] has no {lint}; the floor is \"{want}\""
                )),
                Some(has) if rank(has) < rank(want) => Some(format!(
                    "{at}.{group}] {lint} is \"{has}\", under the floor \"{want}\""
                )),
                Some(_) => None,
            });
        }
    }
    findings
}

fn undocumented(root: &Path, dir: &Path, name: &str) -> Result<Vec<String>> {
    let mut out = Vec::new();
    for path in fs::find(dir, "rs", |n| n == "target")? {
        let rel = path.strip_prefix(root).unwrap_or(&path).display();
        let mut documented = false;
        for (line, n) in fs::read(&path)?.lines().zip(1..) {
            let code = line.split("//").next().unwrap_or_default();
            if code.contains("unsafe {") && !documented && !line.contains("SAFETY:") {
                out.push(format!(
                    "crate {name}: {rel}:{n}: unsafe with no // SAFETY:"
                ));
            }
            let line = line.trim_start();
            documented = line.starts_with("//") && (documented || line.contains("SAFETY:"));
        }
    }
    Ok(out)
}

/// The rust pack's floor holds in `[workspace.lints]` and in each crate's own `[lints]`; `[rust] unsafe_crates` may lift `unsafe_code` but must deny undocumented unsafe blocks.
pub fn run(cx: &Cx) -> Result<Vec<String>> {
    let floor: Value = packs::data("rust/files/lint-floor.toml", "lint floor")?;
    let rust = &cx.config.rust;
    let path = cx.root.join(&rust.manifest);
    let manifest = fs::toml(&path)?;
    let workspace = manifest.pointer("/workspace/lints");
    let Some(lints) = workspace.or_else(|| manifest.get("lints")) else {
        return Ok(vec![format!("{}: no [workspace.lints]", rust.manifest)]);
    };
    let at = format!("{}: [workspace.lints", rust.manifest);
    let mut findings = under(&floor, lints, &at);
    let dir = path.parent().unwrap_or(cx.root);
    let members = cargo::read(dir)?;
    let mut lifted = json!({ "rust": {}, "clippy": floor.get("clippy") });
    if let Some(Value::Object(clippy)) = lifted.get_mut("clippy") {
        clippy.insert("undocumented_unsafe_blocks".into(), "deny".into());
    }
    for m in &members {
        if m.root == "." && workspace.is_none() {
            continue;
        }
        let own = fs::toml(&dir.join(&m.root).join("Cargo.toml"))?;
        let own = own.get("lints").unwrap_or(&Value::Null);
        let at = format!("crate {}: {}/Cargo.toml: [lints", m.name, m.root);
        if rust.unsafe_crates.contains(&m.name) {
            findings.extend(under(&lifted, own, &at));
            findings.extend(undocumented(cx.root, &dir.join(&m.root), &m.name)?);
        } else if own
            .as_object()
            .is_some_and(|o| !o.is_empty() && !o.contains_key("workspace"))
        {
            findings.extend(under(&floor, own, &at));
        }
    }
    let gone = rust.unsafe_crates.iter();
    let gone = gone.filter(|n| !members.iter().any(|m| &m.name == *n));
    findings.extend(gone.map(|n| format!("{PATH}: unsafe_crates: {n} is no workspace member")));
    Ok(findings)
}
