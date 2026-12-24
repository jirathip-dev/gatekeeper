use crate::run::CheckCx as Cx;
use crate::{Result, runner};

/// The prebuilt anti-slop-swift over `[swift] sources`, with the `[swift] extra` rules on; each violation is a finding.
pub fn run(cx: &Cx) -> Result<Vec<String>> {
    let swift = cx.swift()?;
    let enable = format!("--enable={}", swift.extra.join(","));
    let extra = (!swift.extra.is_empty()).then_some(enable.as_str());
    let args: Vec<&str> = extra
        .into_iter()
        .chain(swift.sources.iter().map(String::as_str))
        .collect();
    let out = cx.capture("anti-slop-swift", &args)?;
    let text = runner::stdout(&out);
    let findings = text.lines().filter(|l| l.contains(": error: ["));
    let findings: Vec<String> = findings.map(str::to_owned).collect();
    if findings.is_empty() && !out.status.success() {
        return Err(runner::failed("anti-slop", &out));
    }
    Ok(findings)
}
