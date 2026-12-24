use crate::Result;
use crate::ratchet::{change, trailer};
use crate::run::CheckCx as Cx;

/// No pack gate's list or base-configured `[shrink]` entry grew, loosened or dropped, no ceiling under `ci/ratchet/` was edited, deleted or raised and no law changed against the base, unless a commit carries its `Ratchet:` or `Law:` trailer; a moved `[pin]` lets a pack gate's list grow, never a shrink list.
pub fn run(cx: &Cx) -> Result<Vec<String>> {
    let Some(base) = cx.base else {
        cx.say("no base: nothing to compare");
        return Ok(Vec::new());
    };
    let grown = change::grown(cx.root, base)?;
    let mut touched = change::shrink_touched(cx.root, base, &cx.config.shrink)?;
    touched.extend(change::touched(cx.root, base)?);
    let laws = change::laws(cx.root, base)?;
    if grown.is_empty() && touched.is_empty() && laws.is_empty() {
        cx.say("no list grew, no ceiling rose, no law changed");
        return Ok(Vec::new());
    }
    let bodies = change::bodies(cx.root, base)?;
    let raised = trailer::find(&bodies, "Ratchet");
    let decided = trailer::laws(&bodies);
    if !grown.is_empty() && change::pin_moved(cx.root, base) {
        cx.say("[pin] moved: a release may list more");
    } else {
        touched.splice(0..0, grown);
    }
    touched.retain(|t| !raised.iter().any(|r| r.record.as_ref() == Some(&t.record)));
    let raise = touched.into_iter().map(|t| {
        format!(
            "{}: {} (a raise carries `Ratchet: {} <old> → <new> (#issue, q<N>)`)",
            t.file, t.why, t.record
        )
    });
    let open = laws.into_iter().filter(|t| !decided.contains(&t.record));
    let open = open.map(|t| {
        format!(
            "{}: {}; a law changes with the owner's decision (a commit carries `Law: {} (#issue, q<N>)`)",
            t.file, t.why, t.record
        )
    });
    Ok(raise.chain(open).collect())
}
