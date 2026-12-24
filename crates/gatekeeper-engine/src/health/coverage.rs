use crate::ratchet::trailer::asked;
use crate::run::RunCtx;
use crate::{Error, Result, fs, scope};
use gatekeeper_model::{Coverage, CoverageTool, GateId, Health, Tenths};
use serde_json::Value;
use std::path::Path;

pub(crate) const DIR: &str = "ci/tests/coverage.d";

pub(crate) struct Judged {
    pub lines: Tenths,
    pub note: String,
    pub findings: Vec<String>,
}

fn measured(root: &Path, cov: &Coverage) -> Result<Tenths> {
    let at = &cov.summary;
    let text = fs::read(&root.join(at))?;
    let json: Value = serde_json::from_str(&text).map_err(|e| Error(format!("{at}: {e}")))?;
    totals(cov.tool, &json).ok_or_else(|| {
        Error(format!(
            "{at}: no line totals: is it a {} summary of a run that counted lines?",
            match cov.tool {
                CoverageTool::LlvmCov => "cargo-llvm-cov --json --summary-only",
                CoverageTool::Vitest => "vitest json-summary",
            }
        ))
    })
}

pub(crate) fn totals(tool: CoverageTool, json: &Value) -> Option<Tenths> {
    let (lines, count) = match tool {
        CoverageTool::LlvmCov => (json.pointer("/data/0/totals/lines")?, "count"),
        CoverageTool::Vitest => (json.pointer("/total/lines")?, "total"),
    };
    let num = |k: &str| lines.get(k)?.as_u64();
    Tenths::of(num("covered")?, num(count)?)
}

fn integration(cx: &RunCtx, gate: &GateId) -> Option<Tenths> {
    let health: Health = fs::json(&cx.timings.as_ref()?.join("health.json")).ok()?;
    let mut coverage = health.coverage.into_iter();
    Some(coverage.find(|c| c.gate == *gate)?.lines)
}

pub(crate) fn trailer(line: &str) -> Option<Tenths> {
    let (old, rest) = line.trim().strip_prefix("Coverage: ")?.split_once(" → ")?;
    let (new, refs) = rest.split_once(" (#")?;
    asked(refs)?;
    old.parse::<Tenths>().ok()?;
    new.parse().ok()
}

fn drops(cx: &RunCtx, base: &str, gate: &GateId) -> Result<(Option<Tenths>, Vec<String>)> {
    let (mut floor, mut findings) = (None::<Tenths>, Vec::new());
    for (file, sha, body) in scope::added_by(&cx.root, base, DIR)? {
        let path = cx.root.join(&file);
        if !fs::has_ext(&path, "toml") || !path.exists() {
            continue;
        }
        let table = fs::toml(&path)?;
        let text = |key: &str| table.get(key).and_then(Value::as_str);
        if text("gate") != Some(&gate.to_string()) {
            continue;
        }
        let why = text("why");
        let value = table.get("floor").map(ToString::to_string);
        let at: std::result::Result<Tenths, _> = value.unwrap_or_default().parse();
        let at = at.map_err(|e| Error(format!("{file}: floor {e}")))?;
        if why.is_none_or(|w| w.trim().is_empty()) {
            findings.push(format!("{file}: a drop names its reason in `why`"));
        } else if !body.lines().any(|l| trailer(l) == Some(at)) {
            findings.push(format!(
                "{file}: its commit {sha} carries no `Coverage: <old> → {at} (#issue, q<N>)` trailer naming the owner's decision"
            ));
        } else {
            floor = Some(floor.map_or(at, |f| f.min(at)));
        }
    }
    Ok((floor, findings))
}

pub(crate) fn judge(id: &GateId, cov: &Coverage, cx: &RunCtx) -> Result<Judged> {
    let lines = measured(&cx.root, cov)?;
    let said = |note: String| Judged {
        lines,
        note: format!("line coverage {lines} %{note}"),
        findings: Vec::new(),
    };
    let (Some(base), Some(_)) = (cx.base.as_deref(), cx.facts.head.as_deref()) else {
        return Ok(said(": not a pull request, nothing compared".into()));
    };
    let Some(was) = integration(cx, id) else {
        return Ok(said(
            ": no integration number yet (a first run or an evicted entry), so it passes".into(),
        ));
    };
    let (floor, findings) = drops(cx, base, id)?;
    let mut out = said(format!(" (integration {was} %)"));
    out.findings = findings;
    if Tenths(lines.0 + Tenths::TOLERANCE.0) < was {
        match floor {
            Some(f) if lines >= f => {
                (out.note).extend([": a deliberate drop to ", &f.to_string(), " %"]);
            }
            _ => out.findings.push(format!(
                "line coverage {lines} % is more than {} under the integration branch's {was} %",
                Tenths::TOLERANCE
            )),
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests;
