use super::split;
use std::fmt::Write as _;
use std::ops::Range;

#[derive(Clone, Debug, PartialEq, Eq)]
struct Hunk {
    old: Range<usize>,
    new: Range<usize>,
}

type Lines<'a> = [&'a str];

fn differing(old: &Lines, new: &Lines) -> Vec<Hunk> {
    let (gone, made) = split::marked(old, new);
    let (mut hunks, mut from) = (Vec::new(), (0, 0));
    let run = |marks: &[bool], from: usize| marks.iter().skip(from).take_while(|m| **m).count();
    while from.0 < old.len() || from.1 < new.len() {
        let to = (from.0 + run(&gone, from.0), from.1 + run(&made, from.1));
        if to != from {
            hunks.push(Hunk {
                old: from.0..to.0,
                new: from.1..to.1,
            });
        }
        from = (to.0 + 1, to.1 + 1);
    }
    hunks
}

fn slid(lines: &[&str], hunk: &Range<usize>, most: usize, down: bool) -> usize {
    let same = |a: Option<usize>, b: Option<usize>| {
        let at = |i: Option<usize>| lines.get(i?);
        at(a).is_some() && at(a) == at(b)
    };
    let step = |k: &usize| {
        if down {
            same(Some(hunk.start + k), Some(hunk.end + k))
        } else {
            same(hunk.start.checked_sub(k + 1), hunk.end.checked_sub(k + 1))
        }
    };
    (0..most).take_while(step).count()
}

fn moved(range: &Range<usize>, by: usize, down: bool) -> Range<usize> {
    if down {
        range.start + by..range.end + by
    } else {
        range.start.saturating_sub(by)..range.end.saturating_sub(by)
    }
}

fn settled(old: &[&str], new: &[&str], hunks: Vec<Hunk>) -> Vec<Hunk> {
    let mut out = Vec::<Hunk>::new();
    let mut rest = hunks.into_iter().peekable();
    while let Some(hunk) = rest.next() {
        let (lines, range) = match (hunk.old.is_empty(), hunk.new.is_empty()) {
            (true, false) => (new, &hunk.new),
            (false, true) => (old, &hunk.old),
            _ => {
                out.push(hunk);
                continue;
            }
        };
        let above = out.last().map_or(0, |h| h.old.end);
        let gap = hunk.old.start - above;
        let below = rest.peek().map_or(old.len(), |h| h.old.start) - hunk.old.end;
        let down = slid(lines, range, below, true);
        let shift = |by, down| Hunk {
            old: moved(&hunk.old, by, down),
            new: moved(&hunk.new, by, down),
        };
        if down == below
            && let Some(next) = rest.peek_mut()
        {
            let here = shift(down, true);
            next.old.start = here.old.start;
            next.new.start = here.new.start;
        } else if slid(lines, range, gap, false) == gap
            && let Some(last) = out.last_mut()
        {
            let here = shift(gap, false);
            last.old.end = here.old.end;
            last.new.end = here.new.end;
        } else {
            out.push(shift(down, true));
        }
    }
    out
}

fn place(range: &Range<usize>) -> String {
    match range.len() {
        0 => format!("{},0", range.start),
        1 => (range.start + 1).to_string(),
        n => format!("{},{n}", range.start + 1),
    }
}

fn binary(text: &[u8]) -> bool {
    text.iter().take(8000).any(|b| *b == 0)
}

fn body(old: &str, new: &str) -> String {
    let (old, new): (Vec<&str>, Vec<&str>) = (
        old.split_inclusive('\n').collect(),
        new.split_inclusive('\n').collect(),
    );
    let mut out = String::new();
    for h in settled(&old, &new, differing(&old, &new)) {
        writeln!(out, "@@ -{} +{} @@", place(&h.old), place(&h.new)).ok();
        for (sign, lines, range) in [('-', &old, h.old), ('+', &new, h.new)] {
            for line in lines.get(range).unwrap_or_default() {
                let end = if line.ends_with('\n') {
                    ""
                } else {
                    "\n\\ No newline at end of file\n"
                };
                write!(out, "{sign}{line}{end}").ok();
            }
        }
    }
    out
}

fn quoted(name: &str) -> String {
    let plain = |c: char| !c.is_ascii_control() && !matches!(c, '"' | '\\');
    if name.chars().all(plain) {
        return name.to_owned();
    }
    let mut out = String::from("\"");
    for c in name.chars() {
        match c {
            '\x07' => out.push_str("\\a"),
            '\x08' => out.push_str("\\b"),
            '\t' => out.push_str("\\t"),
            '\n' => out.push_str("\\n"),
            '\x0b' => out.push_str("\\v"),
            '\x0c' => out.push_str("\\f"),
            '\r' => out.push_str("\\r"),
            '"' | '\\' => out.extend(['\\', c]),
            c if c.is_ascii_control() => write!(out, "\\{:03o}", u32::from(c)).unwrap_or(()),
            c => out.push(c),
        }
    }
    out + "\""
}

type File<'a> = (&'a str, &'a [u8]);

pub(super) fn file((was, path): (&str, &str), old: Option<File>, new: Option<File>) -> String {
    let (a, b) = (quoted(&format!("a/{was}")), quoted(&format!("b/{path}")));
    let mut out = format!("diff --git {a} {b}\n");
    if was != path {
        let texts = (old.map_or(&[][..], |f| f.1), new.map_or(&[][..], |f| f.1));
        let alike = super::rename::alike(texts.0, texts.1) / 600;
        writeln!(
            out,
            "similarity index {alike}%\nrename from {}\nrename to {}",
            quoted(was),
            quoted(path)
        )
        .ok();
    }
    match (old, new) {
        (None, Some((mode, _))) => writeln!(out, "new file mode {mode}").ok(),
        (Some((mode, _)), None) => writeln!(out, "deleted file mode {mode}").ok(),
        (Some((was, _)), Some((is, _))) if was != is => {
            writeln!(out, "old mode {was}\nnew mode {is}").ok()
        }
        _ => None,
    };
    let name =
        |side: Option<_>, name: String| side.map_or_else(|| "/dev/null".to_owned(), |()| name);
    let ended = |name: &str| if name.contains(' ') { "\t" } else { "" };
    let (from, to) = (name(old.map(drop), a), name(new.map(drop), b));
    let (was, is) = (old.map_or(&[][..], |f| f.1), new.map_or(&[][..], |f| f.1));
    if was == is {
        return out;
    }
    if binary(was) || binary(is) {
        writeln!(out, "Binary files {from} and {to} differ").ok();
        return out;
    }
    let text = body(&String::from_utf8_lossy(was), &String::from_utf8_lossy(is));
    let (a, b) = (ended(&from), ended(&to));
    out + &format!("--- {from}{a}\n+++ {to}{b}\n{text}")
}
