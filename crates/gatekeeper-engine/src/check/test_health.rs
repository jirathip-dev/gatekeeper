use crate::baseline::Written;
use crate::health::{self, flaky, ratchet};
use crate::ratchet::folder;
use crate::run::CheckCx as Cx;
use crate::{Result, runner};
use gatekeeper_model::{Ceiling, Flaky, Lines, TestId, TestsConfig};
use std::path::Path;

const LOWER: &str = "./.gatekeeper/run baseline core/test-health";

pub(crate) fn lines(root: &Path, tests: &TestsConfig) -> Result<Lines> {
    let files = runner::listed(root, &[])?;
    Ok(health::totals(
        root,
        files.iter().map(String::as_str),
        tests,
    ))
}

fn ratio(lines: Lines) -> String {
    let r = lines.ratio();
    format!("{}.{:02}", r / 100, r % 100)
}

fn renewed(
    cx: &Cx,
    base: &str,
    now: &[(String, std::result::Result<Flaky, String>)],
) -> Result<Vec<String>> {
    let changes = runner::changes(cx.root, &[base, "HEAD", "--", flaky::DIR])?;
    let gone = changes.iter().filter(|(status, _)| status == "D");
    let was = |p: &str| {
        let entry = toml::from_str::<Flaky>(&runner::show(cx.root, base, p)?);
        Some(entry.ok()?.test)
    };
    let tests: Vec<TestId> = gone.filter_map(|(_, p)| was(p)).collect();
    let added = |p: &String| changes.iter().any(|(status, a)| status == "A" && a == p);
    let each = now.iter().filter(|(p, _)| added(p));
    let renewed = each.filter_map(|(p, f)| Some((p, &f.as_ref().ok()?.test)));
    let renewed = renewed.filter(|(_, t)| tests.contains(t));
    Ok(renewed
        .map(|(p, t)| format!("{p}: {t} replaces its deleted entry: a quarantine is never renewed"))
        .collect())
}

fn flaky(cx: &Cx) -> Result<Vec<String>> {
    let entries = flaky::read(cx.root);
    let mut out = match cx.base {
        Some(base) => renewed(cx, base, &entries)?,
        None => Vec::new(),
    };
    for (at, entry) in entries {
        let f = match entry {
            Ok(f) => f,
            Err(e) => {
                out.push(format!("{at}: no flaky entry: {e}"));
                continue;
            }
        };
        let hex = f.sha.len() >= 7 && f.sha.len() <= 40;
        if !hex || !f.sha.chars().all(|c| c.is_ascii_hexdigit()) {
            out.push(format!("{at}: sha `{}` is no commit sha", f.sha));
        }
        if f.since > cx.facts.today {
            out.push(format!(
                "{at}: since {} is after today {}",
                f.since, cx.facts.today
            ));
        }
        match f.issue {
            None => out.push(format!(
                "{at}: {} has no issue: add `issue = <n>`, the issue that fixes it",
                f.test
            )),
            Some(n) if f.until() < cx.facts.today => out.push(format!(
                "{at}: quarantine ended {} (#{n}): fix or delete {}, then delete this file",
                f.until().plus(1),
                f.test
            )),
            Some(_) => {}
        }
    }
    Ok(out)
}

/// The test-to-src line ratio under the lowest ceiling in `ci/tests/ratio.d/`, no ceiling file edited, deleted or raised; each flaky entry with its issue, in its 7 days.
pub fn run(cx: &Cx) -> Result<Vec<String>> {
    let lines = lines(cx.root, &cx.config.tests)?;
    let files = ratchet::read(cx.root)?;
    let mut out = Vec::new();
    if let Some(base) = cx.base {
        let changes = runner::changes(cx.root, &[base, "HEAD", "--", ratchet::DIR])?;
        let broken = folder::broken(&files, &changes, &format!(" ({LOWER})"));
        out.extend(broken.into_iter().map(|(p, why)| format!("{p}: {why}")));
    }
    out.extend(flaky(cx)?);
    let (now, lowest) = (ratio(lines), folder::lowest(&files));
    out.extend(match lowest {
        None => Some(format!(
            "no ceiling in {}: start it ({LOWER})",
            ratchet::DIR
        )),
        Some((at, c)) if !c.holds(lines) => {
            Some(format!("ratio {now} is over the ceiling {c} ({at})"))
        }
        Some((_, c)) if Ceiling::fits(lines) < *c => Some(format!(
            "ratio {now} is a step under the ceiling {c}: lower it ({LOWER})"
        )),
        Some(_) => None,
    });
    let ceiling = lowest.map_or_else(|| "none".to_owned(), |(_, c)| c.to_string());
    let (test, src) = (lines.test, lines.src);
    cx.say(format!(
        "tests {test} / src {src} lines: ratio {now}, ceiling {ceiling}"
    ));
    Ok(out)
}

/// # Errors
pub fn baseline(cx: &Cx) -> Result<Written> {
    let lines = lines(cx.root, &cx.config.tests)?;
    ratchet::write(cx.root, cx.facts.today, lines)
}
