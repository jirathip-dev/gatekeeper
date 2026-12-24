use crate::run::CheckCx as Cx;
use crate::{Result, runner};
use serde_json::Value;

fn named(item: &Value) -> Option<String> {
    match item {
        Value::Array(items) => {
            let names: Vec<_> = items.iter().filter_map(named).collect();
            Some(names.join(", "))
        }
        item => Some(item.get("name")?.as_str()?.to_owned()),
    }
}

fn issues(issue: &Value) -> Option<Vec<String>> {
    let file = issue.get("file")?.as_str()?;
    let kinds = issue.as_object()?.iter();
    let items = kinds.filter_map(|(kind, items)| Some((kind, items.as_array()?)));
    let names = items.flat_map(|(kind, items)| {
        let names = items.iter().filter_map(named);
        names.map(move |name| format!("{file}: {kind}: {name}"))
    });
    Some(names.collect())
}

/// After `[ts] install`, pinned knip with the repo's own knip config; each unused file, export or dependency is a finding.
pub fn run(cx: &Cx) -> Result<Vec<String>> {
    cx.ts_installed()?;
    let out = cx.capture("knip", &["--reporter", "json", "--no-progress"])?;
    let report = runner::report("knip", &out)?;
    let each = report.get("issues").and_then(Value::as_array);
    let each = each.into_iter().flatten().filter_map(issues);
    let findings: Vec<String> = each.flatten().collect();
    if findings.is_empty() && !out.status.success() {
        return Err(runner::failed("knip", &out));
    }
    Ok(findings)
}
