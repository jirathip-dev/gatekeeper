/// One `<word>: [<record>] <old> → <new> (#<issue>, q<N>)` line of a commit body.
#[derive(Debug, PartialEq, Eq)]
pub struct Trailer {
    pub record: Option<String>,
    pub old: u32,
    pub new: u32,
    pub issue: u32,
    pub ask: u32,
}

fn parse(line: &str, word: &str) -> Option<Trailer> {
    let rest = line.trim().strip_prefix(word)?.strip_prefix(": ")?;
    let (left, rest) = rest.split_once(" → ")?;
    let (record, old) = match left.rsplit_once(' ') {
        Some((r, old)) if !r.trim().is_empty() && !r.contains(' ') => (Some(r.to_owned()), old),
        Some(_) => return None,
        None => (None, left),
    };
    let (new, refs) = rest.split_once(" (#")?;
    let (issue, ask) = refs.strip_suffix(')')?.split_once(", q")?;
    let num = |t: &str| {
        t.bytes()
            .all(|b| b.is_ascii_digit())
            .then(|| t.parse().ok())?
    };
    Some(Trailer {
        record,
        old: num(old)?,
        new: num(new)?,
        issue: num(issue)?,
        ask: num(ask)?,
    })
}

/// Every well-formed `<word>:` trailer in the commit bodies, in order.
#[must_use]
pub fn find(bodies: &str, word: &str) -> Vec<Trailer> {
    bodies.lines().filter_map(|l| parse(l, word)).collect()
}

#[must_use]
pub(crate) fn laws(bodies: &str) -> Vec<String> {
    let parse = |line: &str| {
        let rest = line.trim().strip_prefix("Law: ")?;
        let (law, refs) = rest.split_once(" (#")?;
        let (issue, ask) = refs.strip_suffix(')')?.split_once(", q")?;
        let num = |t: &str| !t.is_empty() && t.bytes().all(|b| b.is_ascii_digit());
        let named = law
            .split_once('/')
            .is_some_and(|(p, g)| !p.is_empty() && !g.is_empty());
        (named && !law.contains(' ') && num(issue) && num(ask)).then(|| law.to_owned())
    };
    bodies.lines().filter_map(parse).collect()
}

#[cfg(test)]
mod tests {
    use super::laws;

    #[test]
    fn a_law_trailer_names_pack_gate_issue_and_ask_or_is_no_trailer() {
        let good = "a change\n\n  Law: local/kani (#12, q3)\nLaw: rust/fmt (#1, q20)\n";
        assert_eq!(laws(good), ["local/kani", "rust/fmt"]);
        for bad in [
            "Law: kani (#12, q3)",
            "Law: /kani (#12, q3)",
            "Law: local/ (#12, q3)",
            "Law: local/a b (#12, q3)",
            "Law: local/kani (#, q3)",
            "Law: local/kani (#x, q3)",
            "Law: local/kani (#12, q)",
            "Law: local/kani (#12, qx)",
            "Law: local/kani (#12, q3",
        ] {
            assert_eq!(laws(bad), Vec::<String>::new(), "{bad}");
        }
    }
}
