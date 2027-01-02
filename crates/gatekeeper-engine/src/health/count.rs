use crate::arch::any;
use crate::text::{ext, starts_tail};
use gatekeeper_model::{Lines, TestsConfig};

#[derive(Clone, Copy)]
pub(crate) enum Side {
    Test,
    Src,
    SrcThenTestTail,
}

pub(crate) fn side(path: &str, config: &TestsConfig) -> Option<Side> {
    let (dirs, name) = path.rsplit_once('/').unwrap_or(("", path));
    let dir = |f: &dyn Fn(&str) -> bool| dirs.split('/').any(f);
    let test = match ext(path) {
        "rs" => name == "tests.rs" || dir(&|d| d == "tests" || d == "benches"),
        "ts" | "tsx" | "mts" | "cts" if !name.ends_with(".d.ts") => {
            name.contains(".test.")
                || name.contains(".spec.")
                || dir(&|d| ["__tests__", "tests", "e2e"].contains(&d))
        }
        "swift" => dir(&|d| d.ends_with("Tests")),
        _ => return None,
    };
    if any(&config.exclude, path) {
        return None;
    }
    Some(named(path, config).unwrap_or(match () {
        () if test => Side::Test,
        () if ext(path) == "rs" => Side::SrcThenTestTail,
        () => Side::Src,
    }))
}

fn named(path: &str, config: &TestsConfig) -> Option<Side> {
    if any(&config.exclude, path) {
        None
    } else if any(&config.src, path) {
        Some(Side::Src)
    } else {
        any(&config.test, path).then_some(Side::Test)
    }
}

pub(crate) fn counted(path: &str, config: &TestsConfig) -> Option<Side> {
    named(path, config).or_else(|| side(path, config))
}

pub(crate) fn tagged(side: Side, text: &str) -> impl Iterator<Item = (bool, &str)> {
    let mut tail = matches!(side, Side::Test);
    text.lines().map(move |line| {
        tail = tail || matches!(side, Side::SrcThenTestTail) && starts_tail(line);
        (tail, line)
    })
}

pub(crate) fn lines(side: Side, text: &str) -> Lines {
    let mut out = Lines::default();
    for (test, _) in tagged(side, text).filter(|(_, l)| !l.trim().is_empty()) {
        if test {
            out.test += 1;
        } else {
            out.src += 1;
        }
    }
    out
}

#[cfg(test)]
mod tests;
