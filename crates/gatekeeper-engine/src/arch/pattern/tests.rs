use super::*;

fn hits(pattern: &str, line: &str) -> bool {
    let p = Pattern::new(pattern, false);
    p.expect(pattern).hits(line)
}

fn refused(pattern: &str) -> String {
    match Pattern::new(pattern, false) {
        Ok(_) => panic!("{pattern} is accepted"),
        Err(e) => e,
    }
}

#[test]
fn a_pattern_hits_where_a_plain_reading_of_it_matches() {
    for (pattern, line, want) in [
        ("abc", "xabcx", true),
        ("abc", "abx", false),
        ("", "", true),
        ("a.c", "abc", true),
        ("a.c", "ac", false),
        ("^ab", "ab", true),
        ("^ab", "xab", false),
        ("ab$", "xab", true),
        ("ab$", "abx", false),
        ("a|b", "xb", true),
        ("a|b", "xc", false),
        ("x(a|b)y", "xby", true),
        ("x(a|b)y", "xcy", false),
        ("x(?:a|b)y", "xay", true),
        ("ab*c", "ac", true),
        ("ab*c", "abbbc", true),
        ("ab+c", "ac", false),
        ("ab+c", "abbc", true),
        ("ab?c", "ac", true),
        ("ab?c", "abc", true),
        ("ab?c", "abbc", false),
        ("(ab)+c", "ababc", true),
        ("(a?)?b", "b", true),
        ("(a|b)*c$", "abac", true),
        ("(^|x)a", "xa", true),
    ] {
        assert_eq!(hits(pattern, line), want, "`{pattern}` on `{line}`");
    }
}

#[test]
fn a_class_holds_its_ranges_or_what_is_outside_them() {
    for (pattern, line, want) in [
        ("^[a-c]$", "b", true),
        ("^[a-c]$", "d", false),
        ("^[^a-c]$", "d", true),
        ("^[^a-c]$", "a", false),
        ("^[^a]$", "", false),
        ("^[a-]$", "-", true),
        ("^[a-]$", "b", false),
        ("^[]a]$", "]", true),
        ("^[]a]$", "b", false),
        ("^[a-a]$", "a", true),
        ("^[\\d_]$", "7", true),
        ("^[\\d]]$", "7]", true),
        ("^[\\n-]$", "\n", true),
        ("^[\\]a]$", "]", true),
        ("^\\d$", "5", true),
        ("^\\d$", "a", false),
        ("^\\w\\w\\w\\w$", "aZ9_", true),
        ("^\\w$", "-", false),
        ("^\\s\\s$", " \t", true),
        ("^\\s$", "a", false),
        ("^\\.$", ".", true),
        ("^\\.$", "a", false),
        ("a\\tb\\n", "a\tb\n", true),
    ] {
        assert_eq!(hits(pattern, line), want, "`{pattern}` on `{line}`");
    }
}

#[test]
fn a_word_edge_is_between_a_word_letter_and_what_is_not_one() {
    for (pattern, line, want) in [
        ("\\bab\\b", "x ab y", true),
        ("\\bab\\b", "ab", true),
        ("\\bab\\b", "xab", false),
        ("\\bab\\b", "ab_", false),
        ("\\bab\\b", "ab9", false),
        ("a\\b.", "a-", true),
    ] {
        assert_eq!(hits(pattern, line), want, "`{pattern}` on `{line}`");
    }
}

#[test]
fn any_case_reads_both_the_pattern_and_the_line_in_lower_case() {
    let any = Pattern::new("AbC", true).expect("pattern");
    assert!(any.hits("xaBcx"));
    assert!(!hits("AbC", "abc"));
    assert!(!any.hits("abd"));
}

#[test]
fn what_the_pattern_reader_does_not_know_is_refused_with_its_reason() {
    for (pattern, want) in [
        ("*a", "`*` repeats nothing"),
        ("a|+", "`+` repeats nothing"),
        ("(a*)*", "`*` repeats something that can match nothing"),
        ("(a|b*)+", "`+` repeats something that can match nothing"),
        ("^*", "`*` repeats something that can match nothing"),
        ("(a", "an unclosed `(`"),
        ("a)", "a `)` with no `(`"),
        ("(?=a)", "only `(?:` groups are supported"),
        ("a{2}", "counted repeats `{n}` are not supported"),
        ("a}", "counted repeats `{n}` are not supported"),
        ("[a", "an unclosed `[`"),
        ("[c-a]", "the range `c-a` runs backwards"),
        ("\\q", "`\\q` is not supported"),
        ("a\\", "a trailing `\\`"),
    ] {
        assert_eq!(refused(pattern), want, "{pattern}");
    }
}

#[test]
fn a_line_is_searched_first_for_the_letters_the_pattern_must_start_with() {
    let needles = |p: &str| Pattern::new(p, false).expect(p).needles;
    let some = |all: &[&str]| Some(all.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>());
    assert_eq!(needles("abc.d"), some(&["abc"]));
    assert_eq!(needles("\\bab|^cd"), some(&["ab", "cd"]));
    assert_eq!(needles("(ab|cd)e"), some(&["ab", "cd"]));
    assert_eq!(needles("ab|.c"), None);
    assert_eq!(needles("[ab]c"), None);
    assert_eq!(needles("a*b"), None);
}
