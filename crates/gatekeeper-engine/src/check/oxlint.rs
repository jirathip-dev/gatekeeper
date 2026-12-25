use crate::ratchet::reports::diagnostics;
use crate::run::CheckCx as Cx;
use crate::{Result, packs, runner};
use serde_json::Value;

const FILES: &str = "ts/files/oxlint/";

fn diagnostic(d: &Value) -> Option<String> {
    let text = |key| d.get(key)?.as_str();
    let (file, code) = (text("filename")?, text("code")?);
    Some(format!("{file}: {code}: {}", text("message")?))
}

pub(crate) fn report(cx: &Cx, files: &str, flags: &[&str]) -> Result<Value> {
    let ts = cx.ts()?;
    packs::materialize(files, cx.scratch)?;
    let config = cx.scratch.join("oxlintrc.json");
    let config = config.to_string_lossy();
    let mut args = vec!["-c", &config, "--format", "json"];
    args.extend(flags);
    args.extend(ts.projects.iter().map(String::as_str));
    let out = cx.capture("oxlint", &args)?;
    let report = runner::report("oxlint", &out)?;
    if diagnostics(&report).is_empty() && !out.status.success() {
        return Err(runner::failed("oxlint", &out));
    }
    Ok(report)
}

/// Pinned oxlint over the `[ts]` projects with the pack's config; each diagnostic is a finding.
pub fn run(cx: &Cx) -> Result<Vec<String>> {
    let report = report(cx, FILES, &[])?;
    Ok(diagnostics(&report).iter().filter_map(diagnostic).collect())
}
