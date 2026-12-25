use crate::text::{in_word, numbered, starts_tail, within};
use gatekeeper_model::Glob;
use std::cmp::Reverse;
use std::collections::BTreeMap;

/// A workspace member: its folder from the workspace root, and whether its `pub` items are a published product.
pub struct Member {
    pub dir: String,
    pub published: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Value,
    Type,
}

const KINDS: [(&str, Kind); 8] = [
    ("fn", Kind::Value),
    ("const", Kind::Value),
    ("static", Kind::Value),
    ("struct", Kind::Type),
    ("enum", Kind::Type),
    ("union", Kind::Type),
    ("trait", Kind::Type),
    ("type", Kind::Type),
];

#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
struct Target {
    member: usize,
    part: String,
}

struct Item {
    path: String,
    kind: Kind,
    word: &'static str,
    name: String,
    target: Target,
}

#[derive(Default)]
struct Seen {
    src: u32,
    test: u32,
}

#[derive(Default)]
struct Scan {
    items: Vec<Item>,
    mentions: BTreeMap<String, BTreeMap<Target, Seen>>,
}

fn part(rel: &str, has_lib: bool) -> Option<String> {
    let mut parts = rel.splitn(3, '/');
    let first = parts.next()?;
    let stem = |f: &str| f.trim_end_matches(".rs").to_owned();
    match (first, parts.next(), parts.next()) {
        ("build.rs", None, None) => Some("build".into()),
        ("src", Some("main.rs"), None) => Some("main".into()),
        ("src", Some("bin"), Some(f)) => Some(format!("bin/{}", stem(f.split('/').next()?))),
        ("src", Some(_), _) => Some(if has_lib { "lib" } else { "main" }.into()),
        ("tests" | "benches" | "examples", Some(f), _) => Some(format!("{first}/{}", stem(f))),
        _ => None,
    }
}

fn code(line: &str) -> &str {
    let (mut quoted, mut escaped) = (false, false);
    for (i, c) in line.char_indices() {
        match c {
            _ if escaped => escaped = false,
            '\\' if quoted => escaped = true,
            '"' => quoted = !quoted,
            '/' if !quoted && line.get(i + 1..).is_some_and(|r| r.starts_with('/')) => {
                return line.get(..i).unwrap_or(line);
            }
            _ => {}
        }
    }
    line
}

fn words(text: &str) -> impl Iterator<Item = &str> {
    let first = |c: char| c.is_alphabetic() || c == '_';
    let words = text.split(|c| !in_word(c));
    words.filter(move |w| w.starts_with(first))
}

fn item(line: &str) -> Option<(&'static str, Kind, &str)> {
    let tokens: Vec<&str> = line.strip_prefix("pub ")?.split_whitespace().collect();
    let before_fn = |i: usize| {
        let next = tokens.get(i + 1).copied();
        matches!(next, Some("fn" | "unsafe" | "async" | "extern"))
    };
    let modifier = |(i, t): &(usize, &&str)| {
        matches!(**t, "async" | "unsafe" | "extern")
            || t.starts_with('"')
            || **t == "const" && before_fn(*i)
    };
    let at = tokens.iter().enumerate().find(|it| !modifier(it))?.0;
    let &(word, kind) = KINDS.iter().find(|(k, _)| tokens.get(at) == Some(k))?;
    let mut rest = tokens.iter().skip(at + 1).filter(|t| **t != "mut");
    Some((word, kind, words(rest.next()?).next()?))
}

impl Scan {
    fn read(&mut self, path: &str, text: &str, target: &Target, exempt: bool) {
        let mut in_test = target.part.starts_with("tests/") || target.part.starts_with("benches/");
        let mut exported = false;
        for raw in text.lines() {
            in_test = in_test || starts_tail(raw);
            let line = code(raw).trim();
            let found = item(line).filter(|_| !in_test && !exempt && !exported);
            exported = match line {
                "" => exported,
                l if l.starts_with("#[") => {
                    exported || l.contains("no_mangle") || l.contains("export_name")
                }
                _ => false,
            };
            if line.starts_with("pub use ") {
                continue;
            }
            let named = if line.starts_with("impl ") || line.starts_with("impl<") {
                line.split_once(" for ").map_or("", |(head, _)| head)
            } else {
                line
            };
            let own = found.and_then(|(_, _, name)| words(named).position(|w| w == name));
            let others = words(named).enumerate().filter(|(i, _)| Some(*i) != own);
            for (_, w) in others {
                self.count(w, target, in_test);
            }
            self.items.extend(found.map(|(word, kind, name)| Item {
                path: path.to_owned(),
                kind,
                word,
                name: name.to_owned(),
                target: target.clone(),
            }));
        }
    }

    fn count(&mut self, word: &str, target: &Target, in_test: bool) {
        let seen = self.mentions.entry(word.to_owned()).or_default();
        let seen = seen.entry(target.clone()).or_default();
        if in_test {
            seen.test += 1;
        } else {
            seen.src += 1;
        }
    }

    fn verdict(&self, item: &Item) -> Option<&'static str> {
        let all = || self.mentions.get(&item.name).into_iter().flatten();
        let src: u32 = all().map(|(_, s)| s.src).sum();
        let test: u32 = all().map(|(_, s)| s.test).sum();
        let other = all().any(|(t, _)| *t != item.target);
        match item.kind {
            _ if src == 0 && test > 0 => Some("only tests name it"),
            Kind::Type if src == 0 => Some("nothing names it"),
            Kind::Value if !other => Some("no other crate names it"),
            _ => None,
        }
    }
}

/// The `pub` scan over a workspace's `.rs` files, each `(path from the workspace root, text)`: one finding per `pub` item no other crate names, only tests name, or, for a type, nothing names.
#[must_use]
pub fn scan(members: &[Member], files: &[(String, String)], exported: &[Glob]) -> Vec<String> {
    let has_lib: Vec<bool> = (members.iter())
        .map(|m| {
            files
                .iter()
                .any(|(p, _)| within(&m.dir, p) == Some("src/lib.rs"))
        })
        .collect();
    let mut scan = Scan::default();
    for (path, text) in files {
        let homes = members.iter().zip(&has_lib).enumerate();
        let homes = homes.filter_map(|(i, (m, lib))| Some((i, m, *lib, within(&m.dir, path)?)));
        let home = homes.min_by_key(|(_, m, _, _)| Reverse(m.dir.len()));
        let Some((member, m, has_lib, rel)) = home else {
            continue;
        };
        let Some(part) = part(rel, has_lib) else {
            continue;
        };
        let exempt = m.published || exported.iter().any(|g| g.matches(path));
        scan.read(path, text, &Target { member, part }, exempt);
    }
    numbered(scan.items.iter().filter_map(|it| {
        let why = scan.verdict(it)?;
        Some(format!("{}: pub {} {}: {why}", it.path, it.word, it.name))
    }))
}

#[cfg(test)]
mod tests;
