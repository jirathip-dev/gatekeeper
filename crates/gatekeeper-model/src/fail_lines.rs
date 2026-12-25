use crate::number;
use serde::Deserialize;
use std::num::NonZeroUsize;

/// `[report]`: how a failed gate's log reaches the console.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReportConfig {
    #[serde(default)]
    pub fail_lines: FailLines,
}

/// How many non-empty log lines a failed gate prints: every one, or the first N.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(try_from = "RawFailLines")]
pub enum FailLines {
    #[default]
    All,
    First(usize),
}

#[derive(Deserialize)]
#[serde(untagged)]
enum RawFailLines {
    Count(usize),
    Word(String),
}

impl TryFrom<RawFailLines> for FailLines {
    type Error = String;
    fn try_from(raw: RawFailLines) -> Result<FailLines, String> {
        match raw {
            RawFailLines::Count(n) => n.to_string().parse(),
            RawFailLines::Word(word) => word.parse(),
        }
    }
}

impl std::str::FromStr for FailLines {
    type Err = String;
    fn from_str(s: &str) -> Result<FailLines, String> {
        match s {
            "all" => Ok(FailLines::All),
            n => number::<NonZeroUsize>(n)
                .map(|count| FailLines::First(count.get()))
                .ok_or_else(|| format!("fail_lines is a count above 0 or \"all\", not `{n}`")),
        }
    }
}
