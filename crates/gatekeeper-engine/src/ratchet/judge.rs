use gatekeeper_model::Counted;
use std::collections::BTreeSet;

/// `n` rounded up to a multiple of the step: the ceiling `baseline` writes.
#[must_use]
pub fn fits(n: u32, step: u32) -> u32 {
    n.div_ceil(step.max(1)) * step.max(1)
}

/// A count against the lowest ceiling of its folder: none, over it, or a whole step under it is a finding.
#[must_use]
pub fn ceiling(c: &Counted, lowest: Option<u32>) -> Vec<String> {
    let (name, n, unit) = (&c.name, c.n, c.unit);
    let lower = format!("./.gatekeeper/run baseline {}", c.gate);
    let found = match lowest {
        None => format!("{name}: no ceiling: {lower}"),
        Some(top) if n > top => format!("{name}: {n} {unit}, over the ceiling {top}"),
        Some(top) if n + c.step <= top => {
            format!("{name}: {n} {unit}, a step under the ceiling {top}: {lower}")
        }
        Some(_) => return Vec::new(),
    };
    vec![found]
}

/// The entries of a list's `after` that are new against `before`: neither kept nor moved with their function to another path.
#[must_use]
pub fn added(before: &str, after: &str) -> Vec<String> {
    fn take(gone: &mut Vec<&str>, same: impl Fn(&str) -> bool) -> bool {
        let at = gone.iter().position(|g| same(g));
        at.map(|i| gone.swap_remove(i)).is_some()
    }
    let finding = |l: &str| l.split_once(": ").map_or(l, |(_, f)| f).to_owned();
    let mut gone: Vec<&str> = before.lines().filter(|l| !l.is_empty()).collect();
    let lines = after.lines().filter(|l| !l.is_empty());
    let fresh: Vec<&str> = lines.filter(|l| !take(&mut gone, |g| g == *l)).collect();
    let mut moved = |l: &&str| take(&mut gone, |g| finding(g) == finding(l));
    fresh
        .into_iter()
        .filter(|l| !moved(l))
        .map(str::to_owned)
        .collect()
}

pub(crate) struct ShrinkEntries {
    pub(crate) entries: BTreeSet<String>,
    pub(crate) dupes: Vec<String>,
    pub(crate) invalid: Vec<String>,
}

pub(crate) fn parse_shrink_list(text: &str) -> ShrinkEntries {
    let mut entries = BTreeSet::new();
    let mut dupes = Vec::new();
    let mut invalid = Vec::new();
    for line in text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
    {
        if !crate::config::is_rel_path(line) {
            invalid.push(line.to_owned());
        } else if !entries.insert(line.to_owned()) {
            dupes.push(line.to_owned());
        }
    }
    ShrinkEntries {
        entries,
        dupes,
        invalid,
    }
}

#[cfg(kani)]
#[path = "../../tests/proofs/ratchet.rs"]
mod proofs;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shrink_list_reads_its_paths_and_names_each_double_and_each_bad_one() {
        let got = parse_shrink_list("# old UI\n\n  src/a.rs \nsrc/b.rs\nsrc/a.rs\n/abs\n../up\n");
        assert_eq!(
            got.entries,
            BTreeSet::from(["src/a.rs".to_owned(), "src/b.rs".to_owned()])
        );
        assert_eq!(got.dupes, ["src/a.rs"]);
        assert_eq!(got.invalid, ["/abs", "../up"]);
    }
}
