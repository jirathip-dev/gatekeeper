use crate::{Glob, is_name};
use serde::Deserialize;
use std::collections::BTreeMap;
use std::fmt;

pub const DOCS: [&str; 6] = [
    "README.md",
    "docs/**/*.md",
    "skill/**/*.md",
    "CLAUDE.md",
    "AGENTS.md",
    ".drover/*.md",
];
pub const RECORDS: [&str; 2] = ["docs/architecture/**", "docs/design/**"];
pub const AGENT_TEXT: [&str; 1] = ["skill/**/*.md"];

/// `[docs]` in `.gatekeeper/config.toml`: every key optional, the gate on without the table.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct DocsConfig {
    pub also: Vec<Glob>,
    pub skip: Vec<Glob>,
    pub watch: Vec<Glob>,
    pub watch_skip_heads: Vec<Glob>,
    pub generated: Vec<Glob>,
    pub records: Excuses,
    pub written: Excuses,
    pub names: Option<Names>,
}

/// `glob = "reason"` lines: what is excused, each with a reason that is not empty.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(try_from = "BTreeMap<String, String>")]
pub struct Excuses(pub Vec<Glob>);

impl TryFrom<BTreeMap<String, String>> for Excuses {
    type Error = String;

    fn try_from(m: BTreeMap<String, String>) -> Result<Excuses, String> {
        let globs = m.into_iter().map(|(g, why)| {
            if why.trim().is_empty() {
                return Err(format!("`{g}` needs a reason"));
            }
            Glob::try_from(g)
        });
        globs.collect::<Result<_, String>>().map(Excuses)
    }
}

/// `[docs.names]`: where the real names come from and how each set's names look in a doc.
#[derive(Clone, Debug, Deserialize)]
#[serde(try_from = "RawNames")]
pub struct Names {
    pub source: Source,
    pub sets: BTreeMap<SetName, Vec<Prefix>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawNames {
    run: Option<String>,
    file: Option<String>,
    #[serde(default)]
    sets: BTreeMap<SetName, Vec<Prefix>>,
}

impl TryFrom<RawNames> for Names {
    type Error = String;

    fn try_from(r: RawNames) -> Result<Names, String> {
        let source = match (r.run, r.file) {
            (Some(c), None) => Source::Run(c),
            (None, Some(f)) => Source::File(f),
            _ => return Err("[docs.names] needs exactly one of `run` and `file`".into()),
        };
        Ok(Names {
            source,
            sets: r.sets,
        })
    }
}

/// `run = "…"` or `file = "…"`: exactly one.
#[derive(Clone, Debug)]
pub enum Source {
    Run(String),
    File(String),
}

/// A set's name: lowercase letters, digits and dashes, as a gate's.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
#[serde(try_from = "String")]
pub struct SetName(String);

impl TryFrom<String> for SetName {
    type Error = String;

    fn try_from(s: String) -> Result<SetName, String> {
        if !is_name(&s) {
            return Err(format!(
                "set `{s}`: lowercase letters, digits and dashes only"
            ));
        }
        Ok(SetName(s))
    }
}

impl fmt::Display for SetName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// `<text>{name}`: the text is not empty and `{name}` ends it.
#[derive(Clone, Debug, Deserialize)]
#[serde(try_from = "String")]
pub struct Prefix(String);

impl TryFrom<String> for Prefix {
    type Error = String;

    fn try_from(s: String) -> Result<Prefix, String> {
        match s.strip_suffix("{name}") {
            Some(t) if !t.is_empty() && !t.contains("{name}") => Ok(Prefix(t.to_owned())),
            _ => Err(format!("prefix `{s}`: text, then `{{name}}` at the end")),
        }
    }
}

impl Prefix {
    /// The word a span claims: `Some` when the span starts with the prefix and a word follows it.
    #[must_use]
    pub fn claim<'a>(&self, span: &'a str) -> Option<&'a str> {
        let rest = span.strip_prefix(&self.0)?;
        let end = |c: char| !(c.is_alphanumeric() || c == '_' || c == '-');
        let word = rest.split(end).next()?;
        word.starts_with(char::is_alphanumeric).then_some(word)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_excuse_is_a_glob_with_a_reason() {
        let read = |glob: &str, why: &str| {
            Excuses::try_from(BTreeMap::from([(glob.to_owned(), why.to_owned())]))
        };
        let good = read("a/**", "vendored").expect("excuse");
        assert!(good.0.iter().any(|g| g.matches("a/b")));
        assert_eq!(
            read("a/**", " ").expect_err("empty"),
            "`a/**` needs a reason"
        );
        assert!(read("/a", "why").is_err());
    }

    #[test]
    fn names_come_from_exactly_one_source() {
        let read = |run: Option<&str>, file: Option<&str>| {
            Names::try_from(RawNames {
                run: run.map(str::to_owned),
                file: file.map(str::to_owned),
                sets: BTreeMap::new(),
            })
            .map(|n| n.source)
        };
        assert!(matches!(read(Some("sh n"), None), Ok(Source::Run(c)) if c == "sh n"));
        assert!(matches!(read(None, Some("n")), Ok(Source::File(f)) if f == "n"));
        for (run, file) in [(None, None), (Some("a"), Some("b"))] {
            let err = read(run, file).expect_err("one");
            assert_eq!(err, "[docs.names] needs exactly one of `run` and `file`");
        }
    }

    #[test]
    fn a_set_name_is_plain_and_a_prefix_ends_in_its_name() {
        let set = SetName::try_from("a-1".to_owned()).expect("set");
        assert_eq!(set.to_string(), "a-1");
        for bad in ["", "A", "a_b"] {
            assert!(SetName::try_from(bad.to_owned()).is_err(), "{bad}");
        }
        for bad in ["{name}", "a {name} b", "{name} {name}", "a"] {
            assert!(Prefix::try_from(bad.to_owned()).is_err(), "{bad}");
        }
    }
}
