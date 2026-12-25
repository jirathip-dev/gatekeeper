use super::*;
use crate::testing::Dir;

fn lines(text: &str, rust: bool) -> Vec<usize> {
    let all: Vec<&str> = text.lines().collect();
    let com = comment_lines(&all, rust).into_iter().enumerate();
    com.filter(|(_, c)| *c).map(|(i, _)| i + 1).collect()
}

#[test]
fn a_rust_comment_is_found_past_strings_chars_and_raw_strings() {
    for (text, want) in [
        ("let a = 1;", vec![]),
        ("// a", vec![1]),
        ("a / b", vec![]),
        ("let a = 1; // b", vec![1]),
        ("let a = \"// no\";", vec![]),
        ("let a = \"\\\"// no\";", vec![]),
        ("let a = \"b\"; // c", vec![1]),
        ("let a = \"\nb // no\n\"; // c", vec![3]),
        ("/* a\nb\n*/\nc", vec![1, 2, 3]),
        ("/* a */ b\nc", vec![1]),
        ("/**/ b\nc", vec![1]),
        ("/* a * b\n/ c */\nd", vec![1, 2]),
        ("let a = '\"'; // b", vec![1]),
        ("let a = '\\''; // b\n// c", vec![1, 2]),
        ("let a = '\\u{41}'; let b = \"//\";", vec![]),
        ("fn a<'b>(c: &'b str) {} // d", vec![1]),
        ("fn a<'b>(c: &'b str, d: \"//\") {}", vec![]),
        ("let a = '/'; let b = '/';", vec![]),
        ("/*/ a\nb */\nc", vec![1, 2]),
        ("a: &'b// c", vec![1]),
        ("let a = ['\\n','\"'] // b", vec![1]),
        ("let a = '\\n'// b", vec![1]),
        ("'a' // it's", vec![1]),
    ] {
        assert_eq!(lines(text, true), want, "{text}");
    }
}

#[test]
fn a_raw_string_ends_at_its_own_number_of_hashes() {
    for (text, want) in [
        ("let a = r\"\\\"; // b", vec![1]),
        ("let a = r\"// no\";", vec![]),
        ("let a = r#\"\"// no\"#;", vec![]),
        ("let a = r#\"\"// no\"#; // b", vec![1]),
        ("let a = r##\"\"# // no\"##; // b", vec![1]),
        ("let a = r##\"\"# // no\"##;", vec![]),
        ("let a = r#\"\n// no\n\"#;\n// b", vec![4]),
        ("r\"\\\"; // b", vec![1]),
        ("let r#type = 1; // b", vec![1]),
        ("let a = bar\"\\\" // no\";", vec![]),
    ] {
        assert_eq!(lines(text, true), want, "{text}");
    }
}

#[test]
fn a_ts_comment_is_found_past_its_three_quotes() {
    for (text, want) in [
        ("const a = '// no'", vec![]),
        ("const a = `// no\n// no`", vec![]),
        ("const a = 'b' // c", vec![1]),
        ("const a = 'it\\'s // no'", vec![]),
        ("const a = \"'\" // b", vec![1]),
        ("const a = r\"\\\" // no\"", vec![]),
    ] {
        assert_eq!(lines(text, false), want, "{text}");
    }
}

fn allows(text: &str, at: usize) -> bool {
    let all: Vec<&str> = text.lines().collect();
    allowed(&all, &comment_lines(&all, true), at - 1)
}

#[test]
fn only_a_numbered_todo_a_safety_over_unsafe_and_one_doc_on_a_pub_item_are_allowed() {
    for (text, at, want) in [
        ("// TODO(#12): x", 1, true),
        ("// TODO(#x): x", 1, false),
        ("// TODO: x", 1, false),
        ("// SAFETY: x\nunsafe { a() }", 1, true),
        ("// SAFETY: x\na()", 1, false),
        ("// SAFETY: x", 1, false),
        ("/// a\npub fn b() {}", 1, true),
        ("/// a\nfn b() {}", 1, false),
        ("//// a\npub fn b() {}", 1, false),
        ("// a\npub fn b() {}", 1, false),
        ("/** a */\nexport const b = 1", 1, true),
        ("/** a\npub fn b() {}", 1, false),
        ("/// a\n#[must_use]\n@Dec\npub fn b() {}", 1, true),
        ("let c = 1;\n/// a\npub fn b() {}", 2, true),
        ("/// c\n/// a\npub fn b() {}", 2, false),
        ("/// c\n/// a\npub fn b() {}", 1, false),
        ("/// a", 1, false),
    ] {
        assert_eq!(allows(text, at), want, "line {at} of {text}");
    }
}

fn arch(policy: &str) -> Arch {
    let table = format!("[comments]\npolicy = \"{policy}\"\nexcept = [\"skip.rs\"]\n");
    let text = if policy.is_empty() { "" } else { &table };
    crate::arch::config::parse(text, "arch.toml").expect("arch")
}

#[test]
fn strict_reads_every_code_file_off_only_the_added_lines_and_on_none() {
    let names = ["a.rs", "b.ts", "c.md", "skip.rs"];
    let text = "fn a<'b>() {}\n// one\n// two\n";
    let dir = Dir::of("comments", &names.map(|f| (f, text)));
    dir.write("b.ts", "const a = 1;\n// one\n// two\n");
    let files = names.map(str::to_owned);
    let change = |file: &str, line, added| Change {
        file: file.into(),
        hunk: 1,
        line,
        added,
        created: false,
        text: String::new(),
    };
    let diff = [
        change("a.rs", 1, true),
        change("a.rs", 3, true),
        change("a.rs", 2, false),
        change("skip.rs", 2, true),
    ];
    let at = |policy: &str| -> Vec<String> {
        let found = found(dir.path(), &arch(policy), &diff, &files).into_iter();
        let heads = found.map(|l| l.split(": a comment").next().unwrap_or_default().to_owned());
        heads.collect()
    };
    assert_eq!(at("strict"), ["a.rs:2", "a.rs:3", "b.ts:2", "b.ts:3"]);
    assert_eq!(at("off"), ["a.rs:3"]);
    assert_eq!(at("on"), Vec::<String>::new());
    assert_eq!(at(""), Vec::<String>::new());
}
