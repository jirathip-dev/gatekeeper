use super::baseline::Listed;
use super::config::{Arch, Ban, Layer, Size};
use super::{any, covers, walk};
use crate::fs;
use crate::text::{ext, in_word, is_comment, word};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

pub(crate) const CODE: [&str; 3] = ["rs", "ts", "tsx"];
const SLASHES: [&str; 13] = [
    "js", "jsx", "mjs", "cjs", "mts", "cts", "swift", "go", "kt", "java", "c", "h", "cpp",
];

#[derive(Default)]
pub(crate) struct Scan {
    pub files: Vec<String>,
    pub bad: Vec<String>,
    pub sizes: BTreeMap<String, usize>,
    pub crossed: BTreeSet<String>,
}

pub(crate) fn source(path: &str) -> bool {
    CODE.contains(&ext(path)) || SLASHES.contains(&ext(path))
}

pub(crate) fn scan(root: &Path, a: &Arch, listed: &Listed) -> Scan {
    let mut s = Scan {
        files: walk(root, &a.named()),
        ..Scan::default()
    };
    for p in &s.files.clone() {
        file(root, a, listed, p, &mut s);
    }
    s
}

fn file(root: &Path, a: &Arch, listed: &Listed, p: &str, s: &mut Scan) {
    let code = CODE.contains(&ext(p));
    let bans = a.ban.iter().filter(|b| covers(&b.paths, &b.except, p));
    let bans: Vec<&Ban> = bans.collect();
    let rules = a.size.iter().filter(|r| covers(&r.paths, &r.exclude, p));
    let rules: Vec<&Size> = rules.collect();
    if !code && bans.is_empty() && rules.is_empty() {
        return;
    }
    let slashes = source(p);
    let mut layers = a.layer.iter().filter(|_| code);
    let own = layers.find(|l| covers(&l.paths, &l.exclude, p));
    let src = fs::text(&root.join(p));
    let lines: Vec<&str> = src.lines().collect();
    for (i, text) in lines.iter().enumerate() {
        let at = format!("{p}:{}", i + 1);
        let comment = slashes && is_comment(text);
        let hit = |b: &&&Ban| b.hits(text) && (b.comments || !comment);
        let found = bans.iter().filter(hit);
        s.bad.extend(found.map(|b| {
            let (pattern, reason) = (&b.pattern, &b.reason);
            format!("{at}: `{pattern}` is banned here: {reason}")
        }));
        if let Some(own) = own.filter(|_| !comment) {
            cross(a, own, (p, &at, text), listed, s);
        }
    }
    for r in rules {
        sizes(r, p, &lines, listed, s);
    }
}

fn cross(a: &Arch, own: &Layer, (p, at, l): (&str, &str, &str), listed: &Listed, s: &mut Scan) {
    for t in targets(p, l) {
        let to = a.layer.iter().find(|x| uses(x, &t));
        let to = to.map(|x| &x.name).filter(|x| **x != own.name);
        let Some(to) = to.filter(|x| !own.may_use.contains(x)) else {
            continue;
        };
        let key = format!("{p} -> {to}");
        if !listed.crossings.contains(&key) {
            let (from, may) = (&own.name, &own.may_use);
            s.bad.push(format!(
                "{at}: layer `{from}` uses `{to}` ({t}); its may_use is {may:?}"
            ));
        }
        s.crossed.insert(key);
    }
}

fn sizes(r: &Size, p: &str, lines: &[&str], listed: &Listed, s: &mut Scan) {
    let file = (p.to_owned(), 1, lines.len(), r.max_file_lines);
    let each = fns(lines, ext(p)).into_iter();
    let each = each.map(|(name, at, n)| (format!("{p}:{name}"), at, n, r.max_fn_lines));
    for (key, at, n, max) in std::iter::once(file).chain(each) {
        let Some(max) = max.filter(|&m| n > m) else {
            continue;
        };
        let was = listed.sizes.get(&key);
        if was.is_none_or(|&was| n > was) {
            s.bad.push(format!(
                "{p}:{at}: `{key}` is {n} lines, over {max} (baseline {was:?})"
            ));
        }
        let e = s.sizes.entry(key).or_default();
        *e = n.max(*e);
    }
}

fn uses(l: &Layer, t: &str) -> bool {
    let under =
        |m: &String| t == m || t.starts_with(&format!("{m}::")) || t.starts_with(&format!("{m}/"));
    l.mods.iter().any(under)
        || ["", ".ts", ".tsx", "/index.ts"]
            .iter()
            .any(|x| any(&l.paths, &format!("{t}{x}")))
}

fn rust_targets(l: &str) -> Vec<String> {
    let path = |c: char| !(in_word(c) || c == ':');
    let named = l.split(path).filter(|w| w.contains("::"));
    let mut t: Vec<String> = named.map(String::from).collect();
    if let Some((head, rest)) = l.split_once("::{") {
        let pre = head.rsplit(path).next().unwrap_or_default();
        let items = rest.split(['}', ',']).map(str::trim);
        let items = items.filter(|x| !x.is_empty());
        t.extend(items.map(|x| format!("{pre}::{x}")));
    }
    t
}

fn targets(p: &str, l: &str) -> Vec<String> {
    if ext(p) == "rs" {
        return rust_targets(l);
    }
    let quoted = |s: &str| {
        let s = s.trim_start();
        let q = s.chars().next().filter(|c| "\"'`".contains(*c))?;
        s[1..].split(q).next().map(String::from)
    };
    let after = ["from ", "import(", "require(", "import "].iter();
    let mut after = after.filter_map(|k| l.split_once(k));
    let Some(spec) = after.find_map(|(_, s)| quoted(s)) else {
        return vec![];
    };
    if !spec.starts_with('.') {
        return vec![spec];
    }
    let mut parts: Vec<&str> = p.split('/').collect();
    parts.pop();
    for c in spec.split('/') {
        match c {
            "." => {}
            ".." => drop(parts.pop()),
            c => parts.push(c),
        }
    }
    vec![parts.join("/")]
}

fn fns(lines: &[&str], ext: &str) -> Vec<(String, usize, usize)> {
    let kw = match ext {
        "rs" => "fn ",
        "swift" => "func ",
        "ts" | "tsx" => "function ",
        _ => return vec![],
    };
    let mut v = vec![];
    for (i, l) in lines.iter().enumerate() {
        let t = l.trim_start();
        let after = t.split_once(kw);
        let after = after.filter(|(pre, _)| pre.is_empty() || pre.ends_with(' '));
        let arrow = || {
            let t = t.trim_start_matches("export ");
            let name = t.strip_prefix("const ");
            name.filter(|_| kw == "function " && t.contains("=> {"))
        };
        let name = after.map(|x| x.1).or_else(arrow).map_or("", word);
        if name.is_empty() || l.trim_end().ends_with([';', '}']) {
            continue;
        }
        let indent = |x: &str| x.len() - x.trim_start().len();
        let mut rest = lines.iter().skip(i + 1);
        let end = rest.position(|x| indent(x) == indent(l) && x.trim_start().starts_with('}'));
        v.extend(end.map(|e| (name.to_owned(), i + 1, e + 2)));
    }
    v
}

#[cfg(test)]
mod tests;
