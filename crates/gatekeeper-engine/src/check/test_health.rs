use crate::Result;
use crate::baseline::Written;
use crate::health::ratchet::{self, LOWER};
use crate::health::{self, flaky};
use crate::ratchet::{change, folder};
use crate::repo::{Files, Side};
use crate::run::CheckCx as Cx;
use gatekeeper_model::{Ceiling, Flaky, Lines, TestId};

pub(crate) fn lines(cx: &Cx) -> Result<Lines> {
    let files = cx.repo.files(Files::Tracked)?;
    Ok(health::totals(
        cx.root,
        files.iter().map(String::as_str),
        &cx.config.tests,
    ))
}

fn ratio(lines: Lines) -> String {
    let r = lines.ratio();
    format!("{}.{:02}", r / 100, r % 100)
}

fn renewed(
    cx: &Cx,
    fork: &str,
    now: &[(String, std::result::Result<Flaky, String>)],
) -> Result<Vec<String>> {
    let changes = cx.repo.changes(fork, Side::Head, flaky::DIR)?;
    let gone = changes.iter().filter(|(status, _)| status == "D");
    let was = |p: &str| {
        let entry = toml::from_str::<Flaky>(&cx.repo.show(fork, p)?);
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

fn flaky(cx: &Cx, fork: Option<&str>) -> Result<Vec<String>> {
    let entries = flaky::read(cx.root);
    let mut out = match fork {
        Some(fork) => renewed(cx, fork, &entries)?,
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

/// The test-to-src line ratio under the ceiling in `ci/tests/ratio.d/` (the lowest file of the newest raise), no ceiling file edited or deleted, none raised unless a commit carries its `Ratchet: test-health` trailer; each flaky entry with its issue, in its 7 days.
pub fn run(cx: &Cx) -> Result<Vec<String>> {
    let lines = lines(cx)?;
    let files = ratchet::read(cx.root)?;
    let mut out = Vec::new();
    let fork = cx.base.map(|b| change::fork(cx, b)).transpose()?;
    let fork = fork.as_deref();
    if let (Some(base), Some(fork)) = (cx.base, fork) {
        let changes = cx.repo.changes(fork, Side::Head, ratchet::DIR)?;
        let bodies = if changes.is_empty() {
            String::new()
        } else {
            change::bodies(cx, base)?
        };
        let broken = ratchet::broken(&files, &changes, &bodies);
        out.extend(broken.into_iter().map(|(p, why)| format!("{p}: {why}")));
    }
    out.extend(flaky(cx, fork)?);
    let (now, lowest) = (ratio(lines), folder::lowest(&files));
    out.extend(match lowest {
        None => Some(format!(
            "no ceiling in {}: start it ({LOWER})",
            ratchet::DIR
        )),
        Some((at, c)) if !c.ceiling.holds(lines) => {
            Some(format!("ratio {now} is over the ceiling {c} ({at})"))
        }
        Some((_, c)) if Ceiling::fits(lines) < c.ceiling => Some(format!(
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
    let lines = lines(cx)?;
    ratchet::write(cx.root, cx.facts.today, lines)
}
