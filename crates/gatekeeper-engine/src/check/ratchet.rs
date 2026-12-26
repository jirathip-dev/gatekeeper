use crate::Result;
use crate::ratchet::{change, trailer};
use crate::run::CheckCx as Cx;

pub(crate) fn judged(
    grown: &[change::Grown],
    touched: &[change::Touched],
    laws: &[change::Changed],
    bodies: &str,
) -> Vec<String> {
    let raised = trailer::find(bodies, "Ratchet");
    let decided = trailer::laws(bodies);
    let grown: Vec<_> = grown.iter().map(change::Grown::touched).collect();
    let named = |r: &String| raised.iter().any(|t| t.record.as_ref() == Some(r));
    let held = grown.iter().chain(touched).filter(|t| !named(&t.count));
    let held = held.map(|t| {
        format!(
            "{}: {} (a raise carries `Ratchet: {} <old> → <new> (#issue, q<N>)`)",
            t.file, t.why, t.count
        )
    });
    let open = laws.iter().filter(|c| !decided.contains(&c.law));
    let open = open.map(|c| {
        format!(
            "{}: {}; a law changes with the owner's decision (a commit carries `Law: {} (#issue, q<N>)`)",
            c.file, c.why, c.law
        )
    });
    held.chain(open).collect()
}

/// Since the branch left its base, no pack gate's list or base-configured `[shrink]` entry grew, loosened or dropped, no ceiling under `ci/ratchet/` was edited, deleted or raised and no law (the base's newer ones too) changed, unless a commit carries its `Ratchet:` or `Law:` trailer; a moved `[pin]` lets a pack gate's list grow, never a shrink list.
pub fn run(cx: &Cx) -> Result<Vec<String>> {
    let Some(base) = cx.base else {
        cx.say("no base: nothing to compare");
        return Ok(Vec::new());
    };
    let fork = &change::fork(cx, base)?;
    let mut grown = change::grown(cx, fork)?;
    let mut touched = change::shrink_touched(cx, fork)?;
    touched.extend(change::touched(cx, fork)?);
    let laws = change::laws(cx, base, fork)?;
    if grown.is_empty() && touched.is_empty() && laws.is_empty() {
        cx.say("no list grew, no ceiling rose, no law changed");
        return Ok(Vec::new());
    }
    let bodies = change::bodies(cx, base)?;
    if !grown.is_empty() && change::pin_moved(cx, fork) {
        cx.say("[pin] moved: a release may list more");
        grown.clear();
    }
    Ok(judged(&grown, &touched, &laws, &bodies))
}
