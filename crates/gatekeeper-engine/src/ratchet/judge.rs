use gatekeeper_model::Counted;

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
