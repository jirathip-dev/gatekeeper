use gatekeeper_model::number;

/// One `<word>: [<record>] <old> → <new> (#<issue>, q<N>)` line of a commit body.
#[derive(Debug, PartialEq, Eq)]
pub struct Trailer<T = u32> {
    pub record: Option<String>,
    pub old: T,
    pub new: T,
    pub issue: u32,
    pub ask: u32,
}

pub(crate) fn asked(refs: &str) -> Option<(u32, u32)> {
    let (issue, ask) = refs.strip_suffix(')')?.split_once(", q")?;
    Some((number(issue)?, number(ask)?))
}

fn parse<T>(line: &str, word: &str, value: impl Fn(&str) -> Option<T>) -> Option<Trailer<T>> {
    let rest = line.trim().strip_prefix(word)?.strip_prefix(": ")?;
    let (left, rest) = rest.split_once(" → ")?;
    let (record, old) = match left.rsplit_once(' ') {
        Some((r, old)) if !r.trim().is_empty() && !r.contains(' ') => (Some(r.to_owned()), old),
        Some(_) => return None,
        None => (None, left),
    };
    let (new, refs) = rest.split_once(" (#")?;
    let (issue, ask) = asked(refs)?;
    Some(Trailer {
        record,
        old: value(old)?,
        new: value(new)?,
        issue,
        ask,
    })
}

/// Every well-formed `<word>:` trailer in the commit bodies, in order.
#[must_use]
pub fn find(bodies: &str, word: &str) -> Vec<Trailer> {
    find_as(bodies, word, number)
}

pub(crate) fn find_as<T>(
    bodies: &str,
    word: &str,
    value: impl Fn(&str) -> Option<T>,
) -> Vec<Trailer<T>> {
    let each = bodies.lines();
    each.filter_map(|l| parse(l, word, &value)).collect()
}

#[must_use]
pub(crate) fn laws(bodies: &str) -> Vec<String> {
    let parse = |line: &str| {
        let rest = line.trim().strip_prefix("Law: ")?;
        let (law, refs) = rest.split_once(" (#")?;
        asked(refs)?;
        let (pack, gate) = law.split_once('/')?;
        let named = !pack.is_empty() && !gate.is_empty() && !law.contains(' ');
        named.then(|| law.to_owned())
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
