use std::fmt;

/// Whether `text` holds `needle` with no `inside` character touching it on either side.
#[must_use]
pub fn stands_alone(text: &str, needle: &str, inside: fn(char) -> bool) -> bool {
    text.match_indices(needle)
        .any(|(i, _)| !text[..i].ends_with(inside) && !text[i + needle.len()..].starts_with(inside))
}

/// The fleet's private names for one run; no Display or Serialize, and Debug prints only the count.
pub struct PrivateNames(Vec<String>);

impl PrivateNames {
    /// One name a line, trimmed; `None` when no name is left.
    #[must_use]
    pub fn parse(text: &str) -> Option<PrivateNames> {
        let names = text.lines().map(str::trim).filter(|l| !l.is_empty());
        let names: Vec<String> = names.map(str::to_owned).collect();
        (!names.is_empty()).then_some(PrivateNames(names))
    }

    /// The 1-based number of the first name `line` holds as a whole word, any case; the shared names set fixes the rule.
    #[must_use]
    pub fn hit(&self, line: &str) -> Option<usize> {
        let low = line.to_lowercase();
        let word = |name: &String| stands_alone(&low, &name.to_lowercase(), char::is_alphanumeric);
        self.0.iter().position(word).map(|i| i + 1)
    }

    /// How many names the list holds.
    #[must_use]
    pub fn count(&self) -> usize {
        self.0.len()
    }
}

impl fmt::Debug for PrivateNames {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "PrivateNames({} redacted)", self.0.len())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_hits_as_a_whole_word_in_any_case_and_gives_its_number() {
        let names = PrivateNames::parse("quillmoor\nNorth-Pier\n").expect("names");
        for (line, want) in [
            ("quillmoor", Some(1)),
            ("see QuillMoor.", Some(1)),
            ("at north-pier/x", Some(2)),
            ("xquillmoor quillmoor", Some(1)),
            ("xquillmoor", None),
            ("quillmoors", None),
            ("nothing", None),
        ] {
            assert_eq!(names.hit(line), want, "{line}");
        }
    }
}
