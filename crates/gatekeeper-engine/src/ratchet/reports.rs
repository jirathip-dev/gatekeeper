use crate::{Error, Result};
use serde_json::Value;
use std::collections::BTreeMap;

/// cargo-machete's text report: one `<manifest>: unused dependency: <name>` line per name it lists.
#[must_use]
pub fn machete(stdout: &str) -> Vec<String> {
    let mut manifest = None;
    let mut out = Vec::new();
    for line in stdout.lines() {
        match (line.strip_prefix('\t'), manifest) {
            (Some(name), Some(m)) => out.push(format!("{m}: unused dependency: {}", name.trim())),
            (Some(_), None) => {}
            (None, _) => {
                let m = line
                    .split_once(" -- ")
                    .and_then(|(_, m)| m.strip_suffix(':'));
                manifest = m.map(|m| m.trim_start_matches("./"));
            }
        }
    }
    out
}

/// What one jscpd run found: its duplicated lines, each by format, and its clones.
#[derive(Debug, Default)]
pub struct Duplication {
    pub duplicated_lines: u32,
    pub by_format: BTreeMap<String, u32>,
    pub clones: Vec<String>,
}

impl Duplication {
    /// `rust 120, typescript 8; 5 clones`.
    #[must_use]
    pub fn summary(&self) -> String {
        let each = self.by_format.iter().map(|(f, n)| format!("{f} {n}"));
        let each: Vec<String> = each.collect();
        format!("{}; {} clones", each.join(", "), self.clones.len())
    }
}

/// # Errors
pub fn jscpd(report: &str) -> Result<Duplication> {
    let bad = |e: &dyn std::fmt::Display| Error(format!("jscpd report: {e}"));
    let r: Value = serde_json::from_str(report).map_err(|e| bad(&e))?;
    let read = || {
        let num = |v: &Value, key| u32::try_from(v.get(key)?.as_u64()?).ok();
        let at = |s: &Value| {
            let (name, from, to) = (s.get("name")?.as_str()?, num(s, "start")?, num(s, "end")?);
            Some(format!("{name}:{from}-{to}"))
        };
        let clone = |p: &Value| {
            let (a, b) = (at(p.get("firstFile")?)?, at(p.get("secondFile")?)?);
            Some(format!("{a} ~ {b} ({} lines)", num(p, "lines")?))
        };
        let formats = r.pointer("/statistics/formats")?.as_object()?.iter();
        let clones = r.get("duplicates")?.as_array()?.iter().map(clone);
        let mut found = Duplication {
            duplicated_lines: num(r.pointer("/statistics/total")?, "duplicatedLines")?,
            by_format: formats
                .map(|(f, s)| Some((f.clone(), num(s, "duplicatedLines")?)))
                .collect::<Option<_>>()?,
            clones: clones.collect::<Option<_>>()?,
        };
        found.clones.sort();
        Some(found)
    };
    read().ok_or_else(|| bad(&"a field is missing"))
}

#[derive(PartialEq, Eq, PartialOrd, Ord)]
struct Unit {
    file: String,
    at: u64,
    name: String,
    over: String,
}

fn numbered(mut units: Vec<Unit>) -> Vec<String> {
    units.sort();
    units.dedup();
    let mut seen: BTreeMap<String, u32> = BTreeMap::new();
    let line = |u: Unit| {
        let n = seen
            .entry(format!("{}: {}: {}", u.file, u.name, u.over))
            .or_default();
        *n += 1;
        let name = match *n {
            1 => u.name,
            n => format!("{} #{n}", u.name),
        };
        format!("{}: {name}: {}", u.file, u.over)
    };
    units.into_iter().map(line).collect()
}

fn clippy_unit(line: &str) -> Option<Unit> {
    let m: Value = serde_json::from_str(line).ok()?;
    if m.get("reason")?.as_str()? != "compiler-message" {
        return None;
    }
    let msg = m.get("message")?;
    let (_, max) = msg.get("message")?.as_str()?.rsplit_once('/')?;
    let max = max.trim_end_matches(')');
    let over = match msg.pointer("/code/code")?.as_str()? {
        "clippy::too_many_lines" => format!("over {max} lines"),
        "clippy::cognitive_complexity" => format!("cognitive complexity over {max}"),
        _ => return None,
    };
    let span = msg.pointer("/spans/0")?;
    let text = span.pointer("/text/0/text")?.as_str()?;
    let name = text.split_once("fn ").and_then(|(_, rest)| {
        rest.split(|c: char| !(c.is_alphanumeric() || c == '_'))
            .next()
    });
    Some(Unit {
        file: span.get("file_name")?.as_str()?.to_owned(),
        at: span.get("line_start")?.as_u64()?,
        name: name.map_or_else(|| "fn".to_owned(), |n| format!("fn {n}")),
        over,
    })
}

/// clippy's JSON messages: one `<file>: fn <name>: over <n> lines` or `…: cognitive complexity over <n>` line per function over a threshold.
#[must_use]
pub fn clippy(json_lines: &str) -> Vec<String> {
    numbered(json_lines.lines().filter_map(clippy_unit).collect())
}

fn oxlint_unit(d: &Value) -> Option<Unit> {
    let message = d.get("message")?.as_str()?;
    let (_, max) = message.split_once("Maximum allowed is ")?;
    let max = max.trim_end_matches('.');
    let over = match d.get("code")?.as_str()? {
        "eslint(complexity)" => format!("complexity over {max}"),
        "eslint(max-lines-per-function)" => format!("over {max} lines"),
        _ => return None,
    };
    let name = message.split('`').nth(1);
    Some(Unit {
        file: d.get("filename")?.as_str()?.to_owned(),
        at: d.pointer("/labels/0/span/offset")?.as_u64()?,
        name: name.map_or_else(|| "function".to_owned(), |n| format!("function {n}")),
        over,
    })
}

pub(crate) fn diagnostics(report: &Value) -> &[Value] {
    let found = report.get("diagnostics").and_then(Value::as_array);
    found.map_or(&[], Vec::as_slice)
}

/// oxlint's JSON report: one `<file>: function <name>: complexity over <n>` or `…: over <n> lines` line per function over a threshold; an unnamed one is `function`, the second in a file `function #2`.
#[must_use]
pub fn oxlint(report: &Value) -> Vec<String> {
    numbered(diagnostics(report).iter().filter_map(oxlint_unit).collect())
}

#[cfg(test)]
#[path = "../../tests/props/text.rs"]
mod props;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_duplication_says_its_lines_by_format_and_its_clones() {
        let found = Duplication {
            duplicated_lines: 128,
            by_format: BTreeMap::from([("typescript".into(), 8), ("rust".into(), 120)]),
            clones: vec!["a".into(), "b".into()],
        };
        assert_eq!(found.summary(), "rust 120, typescript 8; 2 clones");
    }
}
