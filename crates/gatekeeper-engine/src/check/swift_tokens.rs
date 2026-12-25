use crate::run::CheckCx as Cx;
use crate::{Result, fs};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

const ALLOWED: &str = ".gatekeeper/tokens-allowed.txt";
const COLOURS: [&str; 24] = [
    "white", "black", "red", "green", "blue", "gray", "grey", "yellow", "orange", "purple", "pink",
    "cyan", "magenta", "teal", "navy", "silver", "maroon", "olive", "lime", "aqua", "fuchsia",
    "mint", "indigo", "brown",
];
const COLOUR_INITS: [&str; 5] = ["red", "white", "hue", ".sRGB", ".displayP3"];
const LABELS: [&str; 29] = [
    "spacing",
    "width",
    "height",
    "minWidth",
    "maxWidth",
    "minHeight",
    "maxHeight",
    "idealWidth",
    "idealHeight",
    "minLength",
    "radius",
    "cornerRadius",
    "lineWidth",
    "size",
    "duration",
    "horizontalSpacing",
    "verticalSpacing",
    "rowGap",
    "gap",
    "gutter",
    "least",
    "x",
    "y",
    "top",
    "bottom",
    "leading",
    "trailing",
    "horizontal",
    "vertical",
];
const CALLS: [&str; 7] = [
    "padding",
    "ui",
    "offset",
    "blur",
    "cornerRadius",
    "milliseconds",
    "seconds",
];

fn is_word(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

fn ident(s: &str) -> &str {
    s.split(|c| !is_word(c)).next().unwrap_or_default()
}

fn number(s: &str) -> Option<&str> {
    let digits = |s: &str| s.bytes().take_while(u8::is_ascii_digit).count();
    let sign = usize::from(s.starts_with('-'));
    let whole = Some(digits(s.get(sign..)?)).filter(|n| *n > 0)?;
    let fraction = s.get(sign + whole..)?.strip_prefix('.').map(digits);
    let fraction = fraction.filter(|n| *n > 0).map_or(0, |n| n + 1);
    let (n, rest) = s.split_at_checked(sign + whole + fraction)?;
    (!rest.starts_with(is_word)).then_some(n)
}

fn call(rest: &str) -> Option<(usize, &str)> {
    let args = rest.strip_prefix('(')?;
    let tail = args
        .strip_prefix('.')
        .and_then(|t| t.get(ident(t).len()..)?.strip_prefix(','))
        .map_or(args, str::trim_start);
    let n = number(tail)?;
    Some((rest.len() - tail.len() + n.len(), n))
}

fn at(rest: &str, prev: Option<char>) -> Option<(String, String)> {
    let colour = |what: String| Some((what.clone(), what));
    if rest.starts_with("#colorLiteral") {
        return colour("#colorLiteral".into());
    }
    if let Some(after) = rest.strip_prefix('.') {
        let name = ident(after);
        let tail = after.get(name.len()..)?;
        let bare = !prev.is_some_and(|p| is_word(p) || p == ')' || p == ']');
        if bare && COLOURS.contains(&name) {
            return colour(format!(".{name}"));
        }
        if let Some(args) = tail.strip_prefix('(').filter(|_| name == "hex") {
            return colour(format!(".hex({}", ident(args)));
        }
        let (len, n) = call(tail).filter(|_| CALLS.contains(&name))?;
        let what = rest.get(..1 + name.len() + len)?.split_whitespace();
        return Some((what.collect::<Vec<_>>().join(" "), n.into()));
    }
    if prev.is_some_and(is_word) || !rest.starts_with(is_word) {
        return None;
    }
    let name = ident(rest);
    let tail = rest.get(name.len()..)?;
    if name == "Color" {
        let init = tail.strip_prefix('(');
        let init = init.and_then(|a| COLOUR_INITS.iter().find(|k| a.starts_with(**k)));
        let member = tail.strip_prefix('.').map(ident);
        let member = member.filter(|m| COLOURS.contains(m));
        let init = init.map(|k| format!("Color({k}"));
        return init
            .or(member.map(|m| format!("Color.{m}")))
            .and_then(colour);
    }
    let n = tail.strip_prefix(':').map(str::trim_start).and_then(number);
    n.filter(|_| LABELS.contains(&name))
        .map(|n| (format!("{name}: {n}"), n.to_owned()))
}

fn raws(src: &str) -> impl Iterator<Item = (String, String)> {
    let mut prev = None;
    src.char_indices()
        .filter_map(move |(i, c)| at(src.get(i..)?, prev.replace(c)))
}

fn allowed(root: &Path) -> Result<(BTreeSet<String>, BTreeSet<String>)> {
    let text = fs::read_opt(&root.join(ALLOWED))?.unwrap_or_default();
    let of = |kind: &str| {
        let lines = text.lines().map(str::split_whitespace);
        let mine =
            lines.filter_map(|mut words| words.next().filter(|w| *w == kind).and(words.next()));
        mine.map(str::to_owned).collect()
    };
    Ok((of("swift"), of("file")))
}

/// No raw colour or raw size in the `[swift] tokens` folders but the allow-list's; each occurrence is a numbered finding for the baseline.
pub fn run(cx: &Cx) -> Result<Vec<String>> {
    let swift = cx.swift()?;
    let (values, skip) = allowed(cx.root)?;
    let mut findings = Vec::new();
    let mut files = Vec::new();
    for dir in &swift.tokens {
        let dir = dir.trim_end_matches('/');
        let top = cx.root.join(dir);
        for path in fs::find(&top, "swift", |n| n.starts_with('.'))? {
            let rel = path.strip_prefix(&top).unwrap_or(&path);
            files.push((format!("{dir}/{}", rel.display()), path));
        }
    }
    for (file, path) in files.iter().filter(|(file, _)| !skip.contains(file)) {
        let src = fs::read(path)?;
        let mut seen: BTreeMap<String, usize> = BTreeMap::new();
        for (what, raw) in raws(&src) {
            let zero = raw
                .trim_start_matches('-')
                .bytes()
                .all(|b| b == b'0' || b == b'.');
            if zero || values.contains(&raw) {
                continue;
            }
            let n = seen.entry(what.clone()).or_default();
            *n += 1;
            findings.push(format!("{file}: raw `{what}` #{n}"));
        }
    }
    Ok(findings)
}
