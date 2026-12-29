use crate::{Error, Result};
use gatekeeper_model::{Case, Ended, Millis, Runner, number};
use std::path::Path;

fn unescape(text: &str) -> String {
    let named = [
        ("&lt;", "<"),
        ("&gt;", ">"),
        ("&quot;", "\""),
        ("&apos;", "'"),
    ];
    let out = named
        .iter()
        .fold(text.to_owned(), |t, (from, to)| t.replace(from, to));
    out.replace("&amp;", "&")
}

fn attr(tag: &str, key: &str) -> Option<String> {
    let (_, rest) = tag.split_once(&format!(" {key}=\""))?;
    let (value, _) = rest.split_once('"')?;
    Some(unescape(value))
}

fn millis(secs: &str) -> Option<Millis> {
    let (whole, frac) = secs.split_once('.').unwrap_or((secs, ""));
    let frac: String = frac.chars().chain("000".chars()).take(3).collect();
    let whole: u64 = number(if whole.is_empty() { "0" } else { whole })?;
    Some(Millis(
        whole.checked_mul(1000)?.checked_add(number(&frac)?)?,
    ))
}

fn case(tag: &str, body: &str) -> Result<Case> {
    let field = |key| attr(tag, key).ok_or_else(|| Error(format!("a testcase without `{key}`")));
    let time = attr(tag, "time").unwrap_or_default();
    let ended = match () {
        () if body.contains("<failure") || body.contains("<error") => Ended::Failed,
        () if body.contains("<skipped") => Ended::Skipped,
        () => Ended::Passed,
    };
    Ok(Case {
        class: field("classname")?,
        name: field("name")?,
        took: millis(&time).ok_or_else(|| Error(format!("a testcase's time `{time}`")))?,
        ended,
    })
}

fn plain(line: &str) -> String {
    let mut parts = line.split('\u{1b}');
    let first = parts.next().unwrap_or_default().to_owned();
    let rest = parts.filter_map(|p| p.split_once(|c: char| c.is_ascii_alphabetic()));
    rest.fold(first, |line, (_, text)| line + text)
}

fn is_id(line: &str, id: &str) -> bool {
    let line = plain(line);
    let ran = line.trim_start().strip_prefix("Nextest run ID ");
    let ran = ran.and_then(|r| r.split_once(" with nextest profile: "));
    ran.is_some_and(|(ran, _)| ran == id)
}

fn is_file(line: &str, path: &Path) -> bool {
    let line = plain(line);
    let to = line.trim().strip_prefix("JUNIT report written to ");
    to.is_some_and(|to| Path::new(to) == path)
}

/// Whether the run that `printed` this wrote `junit` at `path`: nextest's line names the id its report carries, vitest's the file it wrote.
#[must_use]
pub fn is_of(runner: Runner, (junit, path): (&str, &Path), printed: &str) -> bool {
    match runner {
        Runner::Nextest => {
            let tag = junit.split_once("<testsuites").map_or("", |(_, rest)| rest);
            let tag = tag.split_once('>').map_or("", |(tag, _)| tag);
            let id = attr(tag, "uuid").filter(|id| !id.is_empty());
            id.is_some_and(|id| printed.lines().any(|line| is_id(line, &id)))
        }
        Runner::Vitest => printed.lines().any(|line| is_file(line, path)),
    }
}

/// # Errors
pub fn read(junit: &str) -> Result<Vec<Case>> {
    if !junit.contains("<testsuite") {
        return Err(Error("not a JUnit file: no `testsuite`".into()));
    }
    let mut cases = Vec::new();
    let mut rest = junit;
    while let Some((_, after)) = rest.split_once("<testcase") {
        let (tag, after) = after
            .split_once('>')
            .ok_or_else(|| Error("an unclosed `testcase`".into()))?;
        let (body, after) = match tag.strip_suffix('/') {
            Some(_) => ("", after),
            None => after
                .split_once("</testcase>")
                .ok_or_else(|| Error("a `testcase` without its end".into()))?,
        };
        cases.push(case(tag, body)?);
        rest = after;
    }
    Ok(cases)
}
