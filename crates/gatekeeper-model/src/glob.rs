use serde::{Deserialize, Serialize};
use std::fmt;

/// A repo-relative path pattern: `**` any number of folders, `*` and `?` inside one name.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Glob(String);

impl Glob {
    #[must_use]
    pub fn matches(&self, path: &str) -> bool {
        let pattern: Vec<&str> = self.0.split('/').collect();
        let path: Vec<&str> = path.split('/').collect();
        folders(&pattern, &path)
    }

    /// The folders before the first wildcard or the file name: where a search for matches starts.
    #[must_use]
    pub fn dir(&self) -> String {
        let parts: Vec<&str> = self.0.split('/').collect();
        let fixed = parts.iter().take_while(|p| !p.contains(['*', '?']));
        let fixed: Vec<&str> = fixed.take(parts.len().saturating_sub(1)).copied().collect();
        fixed.join("/")
    }
}

fn folders(pattern: &[&str], path: &[&str]) -> bool {
    match (pattern.split_first(), path.split_first()) {
        (None, None) => true,
        (Some((&"**", rest)), _) => {
            folders(rest, path) || path.split_first().is_some_and(|(_, p)| folders(pattern, p))
        }
        (Some((want, rest)), Some((name, tail))) => {
            one(want.as_bytes(), name.as_bytes()) && folders(rest, tail)
        }
        _ => false,
    }
}

fn one(want: &[u8], name: &[u8]) -> bool {
    match (want.split_first(), name.split_first()) {
        (None, None) => true,
        (Some((b'*', rest)), _) => {
            one(rest, name) || name.split_first().is_some_and(|(_, n)| one(want, n))
        }
        (Some((b'?', rest)), Some((_, tail))) => one(rest, tail),
        (Some((w, rest)), Some((n, tail))) => w == n && one(rest, tail),
        _ => false,
    }
}

impl TryFrom<String> for Glob {
    type Error = String;

    fn try_from(s: String) -> Result<Glob, String> {
        let bad = s.contains('\\') || s.split('/').any(|p| p.is_empty() || p == "." || p == "..");
        if bad {
            return Err(format!("`{s}` is not a repo-relative glob"));
        }
        Ok(Glob(s))
    }
}

impl From<Glob> for String {
    fn from(g: Glob) -> String {
        g.0
    }
}

impl fmt::Display for Glob {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

#[cfg(kani)]
#[path = "../tests/proofs/glob.rs"]
mod proofs;

#[cfg(test)]
mod tests {
    use super::*;

    fn glob(s: &str) -> Glob {
        Glob::try_from(s.to_owned()).expect(s)
    }

    #[test]
    fn stars_match_folders_names_and_letters_and_nothing_else() {
        for (pattern, path, want) in [
            ("a/b.rs", "a/b.rs", true),
            ("a/b.rs", "a/c.rs", false),
            ("a/b.rs", "a/b.rs/c", false),
            ("a/b/c", "a/b", false),
            ("**", "a/b/c", true),
            ("a/**", "a/b/c", true),
            ("a/**/z", "a/z", true),
            ("a/**/z", "a/b/c/z", true),
            ("a/**/z", "a/b/c/y", false),
            ("a/*.rs", "a/b.rs", true),
            ("a/*.rs", "a/.rs", true),
            ("a/*.rs", "a/b/c.rs", false),
            ("a/*b*", "a/xxbyy", true),
            ("a/*b*", "a/xxyy", false),
            ("a/?.rs", "a/b.rs", true),
            ("a/?.rs", "a/.rs", false),
            ("a/?.rs", "a/bc.rs", false),
            ("ab", "a", false),
        ] {
            assert_eq!(glob(pattern).matches(path), want, "{pattern} on {path}");
        }
    }

    #[test]
    fn a_search_starts_at_the_folders_before_the_first_wildcard() {
        for (pattern, want) in [
            ("a/b/*.rs", "a/b"),
            ("a/b?/c/d.rs", "a"),
            ("a/b/c.rs", "a/b"),
            ("c.rs", ""),
            ("**/c", ""),
        ] {
            assert_eq!(glob(pattern).dir(), want, "{pattern}");
        }
    }

    #[test]
    fn a_glob_is_repo_relative_and_reads_back_as_written() {
        for bad in ["", "/a", "a//b", "a/", "./a", "a/../b", "a\\b"] {
            let err = Glob::try_from(bad.to_owned()).expect_err(bad);
            assert_eq!(err, format!("`{bad}` is not a repo-relative glob"));
        }
        assert_eq!(glob("a/**").to_string(), "a/**");
        assert_eq!(String::from(glob("a/**")), "a/**");
    }
}
