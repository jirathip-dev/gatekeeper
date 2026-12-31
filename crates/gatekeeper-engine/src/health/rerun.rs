use crate::{Error, Result};
use gatekeeper_model::{Case, Ended, Runner, TestId};
use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;
use std::{iter, mem};

/// One call of the runner names at most this many tests, or test files for vitest: more take several calls.
pub const MOST: usize = 200;

pub(crate) const PASSES: usize = 3;

pub(crate) fn quoted(text: &str) -> String {
    format!("'{}'", text.replace('\'', r"'\''"))
}

/// The test files of the rerun set, for a `[select]` gate's `{files}`.
#[must_use]
pub fn files(again: &[&Case], root: &str) -> Vec<String> {
    let files: BTreeSet<String> = again.iter().map(|c| under(root, &c.class)).collect();
    files.into_iter().collect()
}

/// A `JUnit` `classname` of vitest as a repo path: it is relative to `[timed] root`.
#[must_use]
pub fn under(root: &str, class: &str) -> String {
    match root.trim_end_matches('/') {
        "" | "." => class.to_owned(),
        root => format!("{root}/{class}"),
    }
}

/// The rerun set in the calls that run it once: each test is in one call, and a vitest file is never split.
#[must_use]
pub fn calls<'a>(runner: Runner, again: &[&'a Case]) -> Vec<Vec<&'a Case>> {
    match runner {
        Runner::Nextest => again.chunks(MOST).map(<[_]>::to_vec).collect(),
        Runner::Vitest => {
            let mut files = BTreeMap::<&str, Vec<&Case>>::new();
            for case in again {
                files.entry(&case.class).or_default().push(case);
            }
            let files: Vec<Vec<&Case>> = files.into_values().collect();
            files.chunks(MOST).map(<[_]>::concat).collect()
        }
    }
}

fn adds(named: &str, path: &str) -> bool {
    let folders = named.match_indices('/').map(|(at, _)| at + 1);
    let mut shared = iter::once(0).chain(folders);
    shared.any(|at| path.starts_with(&named[..at]) && path[at..].contains(&named[at..]))
}

fn glob(path: &str) -> String {
    let mut out = String::new();
    let mut chars = path.chars().peekable();
    while let Some(c) = chars.next() {
        let opens = "+@".contains(c) && chars.peek() == Some(&'(');
        if opens || r"!()[]{}*?|\".contains(c) {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// Vitest runs each file whose path holds a named one's, from its own folder and in any case: an `--exclude` for each of `all` it would add to `named`.
#[must_use]
pub fn excludes(named: &[String], all: &BTreeSet<String>, root: &str) -> Vec<String> {
    let lower: Vec<String> = named.iter().map(|f| f.to_lowercase()).collect();
    let added = all.iter().filter(|path| {
        let lowered = path.to_lowercase();
        lower.iter().any(|f| adds(f, &lowered)) && !named.contains(path)
    });
    let globs = added.map(|path| glob(&format!("{root}/{path}")));
    globs.map(|g| format!("--exclude={g}")).collect()
}

pub(crate) fn without(only: String, excludes: &[String]) -> String {
    let each = excludes.iter().map(|e| quoted(e));
    each.fold(only, |only, exclude| only + " " + &exclude)
}

pub(crate) fn kept(named: &[&Case], mut cases: Vec<Case>, code: i32) -> Result<Vec<Case>> {
    if code != 0 && cases.iter().all(|c| c.ended != Ended::Failed) {
        return Err(Error(format!(
            "a rerun exited {code}, and its JUnit file has no failed test"
        )));
    }
    let named: BTreeSet<TestId> = named.iter().map(|c| c.id()).collect();
    cases.retain(|c| c.ended == Ended::Failed || named.contains(&c.id()));
    Ok(cases)
}

pub(crate) fn killed(pass: usize, again: usize, runs: &[Vec<Case>]) -> String {
    let failed = runs.iter().flatten().filter(|c| c.ended == Ended::Failed);
    let failed: BTreeSet<String> = failed.map(|c| c.id().to_string()).collect();
    let failed = match failed.len() {
        0 => "no test".to_owned(),
        1 => "1 test".to_owned(),
        n => format!("{n} tests"),
    };
    format!(
        "killed in pass {pass} of {PASSES}, a rerun of {again} of the tests: {failed} had failed in the calls that finished"
    )
}

/// `{only}`: the runner's own filter for exactly these tests; empty for none.
#[must_use]
pub fn only(runner: Runner, again: &[&Case]) -> String {
    if again.is_empty() {
        return String::new();
    }
    match runner {
        Runner::Nextest => {
            let each: Vec<String> = again
                .iter()
                .map(|c| format!("(binary_id(={}) & test(={}))", c.class, c.name))
                .collect();
            format!("-E {}", quoted(&each.join(" | ")))
        }
        Runner::Vitest => {
            let files: BTreeSet<&str> = again.iter().map(|c| c.class.as_str()).collect();
            let each: Vec<String> = files.into_iter().map(quoted).collect();
            each.join(" ")
        }
    }
}

const FILTERSETS: [&str; 2] = ["--filterset", "--filter-expr"];
const SWITCHES: &str = "vr";

struct Word {
    at: Range<usize>,
    text: String,
}

#[derive(Default)]
struct Words {
    commands: Vec<Vec<Word>>,
    open: Option<usize>,
    text: String,
    quote: Option<char>,
    nested: usize,
}

impl Words {
    fn close(&mut self, at: usize) {
        let text = mem::take(&mut self.text);
        let word = self.open.take().map(|from| Word { at: from..at, text });
        if let Some(command) = self.commands.last_mut() {
            command.extend(word);
        }
    }

    fn push(&mut self, at: usize, c: char) {
        self.open = self.open.or(Some(at));
        self.text.push(c);
    }

    fn plain(&mut self, at: usize, c: char, before: char) {
        match c {
            '(' if before == '$' || self.nested > 0 => self.nested += 1,
            ')' if self.nested > 0 => self.nested -= 1,
            _ if self.nested > 0 => {}
            '&' if before == '>' => {}
            ';' | '&' | '|' | '\n' | '(' | ')' => {
                self.close(at);
                self.commands.push(Vec::new());
            }
            c if c.is_whitespace() => self.close(at),
            c => self.push(at, c),
        }
    }

    fn read(&mut self, at: usize, c: char, before: char) {
        match (self.quote, c) {
            (Some(quote), c) if c == quote => self.quote = None,
            (Some(_), c) => self.push(at, c),
            (None, '\'' | '"') => {
                self.open = self.open.or(Some(at));
                self.quote = Some(c);
            }
            (None, c) => self.plain(at, c, before),
        }
    }

    fn comment(&self, c: char, before: char) -> bool {
        let starts = before.is_whitespace() || ";&|()".contains(before);
        c == '#' && self.quote.is_none() && starts
    }

    fn escaped(&mut self, at: usize, c: char) {
        if c == '\n' {
            return;
        }
        if self.quote.is_some() {
            self.push(at, '\\');
        }
        self.push(at, c);
    }
}

fn commands(line: &str) -> Vec<Vec<Word>> {
    let mut words = Words {
        commands: vec![Vec::new()],
        ..Words::default()
    };
    let (mut chars, mut before) = (line.char_indices(), ' ');
    while let Some((mut at, mut c)) = chars.next() {
        if words.comment(c, before) {
            let Some(end) = chars.find(|(_, c)| *c == '\n') else {
                break;
            };
            (at, c) = end;
        }
        if c != '\\' || words.quote == Some('\'') {
            words.read(at, c, before);
            before = c;
        } else if let Some((_, c)) = chars.next() {
            words.escaped(at, c);
            before = if c == '\n' { before } else { '\\' };
        }
    }
    words.close(line.len());
    words.commands
}

struct Filterset {
    kept: String,
    apart: bool,
}

fn filterset(word: &str) -> Option<Filterset> {
    if let Some(value) = FILTERSETS.iter().find_map(|f| word.strip_prefix(f)) {
        let own = value.is_empty() || value.starts_with('=');
        return own.then(|| Filterset {
            kept: String::new(),
            apart: value.is_empty(),
        });
    }
    let (switches, value) = word.strip_prefix('-')?.split_once('E')?;
    let own = switches.chars().all(|c| SWITCHES.contains(c));
    own.then(|| Filterset {
        kept: match switches {
            "" => String::new(),
            _ => format!("-{switches}"),
        },
        apart: value.is_empty(),
    })
}

/// The line of a rerun: nextest adds up its filtersets, so the command that takes `{only}` loses its own.
#[must_use]
pub fn narrowed(runner: Runner, line: &str) -> String {
    let mut out = line.to_owned();
    if runner == Runner::Vitest {
        return out;
    }
    let mut own = Vec::new();
    for command in commands(line) {
        if !command.iter().any(|w| w.text.contains("{only}")) {
            continue;
        }
        let from = command.iter().position(|w| w.text == "nextest");
        let args = command.into_iter().skip(from.unwrap_or(0));
        let mut args = args.take_while(|w| w.text != "--");
        while let Some(word) = args.next() {
            let Some(set) = filterset(&word.text) else {
                continue;
            };
            own.push((word.at, set.kept));
            if set.apart {
                own.extend(args.next().map(|w| (w.at, String::new())));
            }
        }
    }
    for (word, kept) in own.into_iter().rev() {
        out.replace_range(word, &kept);
    }
    out
}
