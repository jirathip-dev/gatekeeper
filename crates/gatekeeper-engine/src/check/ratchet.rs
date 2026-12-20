use crate::Result;
use crate::ratchet::{change, trailer};
use crate::run::CheckCx as Cx;

fn raise(record: &str) -> String {
    format!("a raise carries `Ratchet: {record} <old> → <new> (#issue, q<N>)`")
}

fn grown_line(g: &change::Grown) -> String {
    let s = if g.added == 1 { "" } else { "s" };
    let raise = raise(&g.gate);
    format!(
        "{}: {} line{s} added; a list only shrinks ({raise})",
        g.list, g.added
    )
}

/// No pack gate's list or base-configured `[shrink]` entry grew, loosened or dropped, no ceiling under `ci/ratchet/` was edited, deleted or raised and no law changed against the base, unless a commit carries its `Ratchet:` or `Law:` trailer; a moved `[pin]` lets a pack gate's list grow, never a shrink list.
pub fn run(cx: &Cx) -> Result<Vec<String>> {
    let Some(base) = cx.base else {
        cx.note.set("no base: nothing to compare".into()).ok();
        return Ok(Vec::new());
    };
    let grown = change::grown(cx.root, base)?;
    let mut touched = change::shrink_touched(cx.root, base, &cx.config.shrink)?;
    touched.extend(change::touched(cx.root, base)?);
    let laws = change::laws(cx.root, base)?;
    if grown.is_empty() && touched.is_empty() && laws.is_empty() {
        cx.note
            .set("no list grew, no ceiling rose, no law changed".into())
            .ok();
        return Ok(Vec::new());
    }
    let bodies = change::bodies(cx.root, base)?;
    let raised = trailer::find(&bodies, "Ratchet");
    let decided = trailer::laws(&bodies);
    let named = |r: &str| raised.iter().any(|t| t.record.as_deref() == Some(r));
    let mut out = Vec::new();
    if !grown.is_empty() && change::pin_moved(cx.root, base) {
        cx.note
            .set("[pin] moved: a release may list more".into())
            .ok();
    } else {
        out.extend(grown.iter().filter(|g| !named(&g.gate)).map(grown_line));
    }
    let held = touched.into_iter().filter(|t| !named(&t.count));
    out.extend(held.map(|t| format!("{}: {} ({})", t.file, t.why, raise(&t.count))));
    let open = laws.into_iter().filter(|c| !decided.contains(&c.law));
    out.extend(open.map(|c| {
        format!(
            "{}: {}; a law changes with the owner's decision (a commit carries `Law: {} (#issue, q<N>)`)",
            c.file, c.why, c.law
        )
    }));
    Ok(out)
}
