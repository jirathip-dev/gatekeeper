use super::*;

#[test]
fn a_file_is_a_part_of_its_crate() {
    let each = [
        ("build.rs", Some("build")),
        ("src/main.rs", Some("main")),
        ("src/bin/tool.rs", Some("bin/tool")),
        ("src/bin/tool/main.rs", Some("bin/tool")),
        ("src/a.rs", Some("lib")),
        ("src/main/a.rs", Some("lib")),
        ("tests/it.rs", Some("tests/it")),
        ("benches/b/main.rs", Some("benches/b")),
        ("notes.rs", None),
        ("build/a.rs", None),
    ];
    for (rel, want) in each {
        assert_eq!(part(rel, true).as_deref(), want, "{rel}");
    }
    assert_eq!(part("src/a.rs", false).as_deref(), Some("main"));
}

#[test]
fn a_line_s_code_ends_at_its_comment_and_not_in_a_string() {
    let each = [
        ("a // b", "a "),
        ("a / b", "a / b"),
        ("\"http://x\" // b", "\"http://x\" "),
        ("\"a\\\"//\" // b", "\"a\\\"//\" "),
        ("\"\\\\\" // b", "\"\\\\\" "),
        ("\\\"x\" // b", "\\\"x\" "),
        ("\"a\" / \"b\"", "\"a\" / \"b\""),
        ("// b", ""),
    ];
    for (line, want) in each {
        assert_eq!(code(line), want, "{line}");
    }
}

#[test]
fn a_word_starts_with_a_letter_or_an_underscore() {
    let got: Vec<&str> = words("a1 _b 2c d-e é (f_g)").collect();
    assert_eq!(got, ["a1", "_b", "d", "e", "é", "f_g"]);
}

#[test]
fn an_item_is_named_past_its_modifiers() {
    let each = [
        ("pub fn a() {", Some(("fn", "a"))),
        ("pub const fn a() {", Some(("fn", "a"))),
        ("pub const unsafe extern \"C\" fn a() {", Some(("fn", "a"))),
        ("pub extern \"C\" fn a() {", Some(("fn", "a"))),
        ("pub async fn a() {", Some(("fn", "a"))),
        ("pub const A: u8 = 1;", Some(("const", "A"))),
        ("pub static mut A: u8 = 1;", Some(("static", "A"))),
        ("pub unsafe trait A {", Some(("trait", "A"))),
        ("pub struct A<T> {", Some(("struct", "A"))),
        ("pub mod a;", None),
        ("fn a() {", None),
    ];
    for (line, want) in each {
        let got = item(line).map(|(word, _, name)| (word, name));
        assert_eq!(got, want, "{line}");
    }
}

fn findings(text: &str) -> Vec<String> {
    let member = Member {
        dir: "a".to_owned(),
        published: false,
    };
    let files = [("a/src/lib.rs".to_owned(), text.to_owned())];
    let found = scan(&[member], &files, &[]);
    let said = found
        .iter()
        .filter_map(|f| f.strip_prefix("a/src/lib.rs: "));
    said.map(str::to_owned).collect()
}

#[test]
fn an_exported_symbol_is_used_and_only_it() {
    let alone = |name: &str| format!("pub fn {name}: no other crate names it");
    let text = "#[no_mangle]\n\n#[inline]\npub fn a() {}\npub fn b() {}\n";
    assert_eq!(findings(text), [alone("b")]);
    let text = "#[export_name = \"x\"]\npub fn a() {}\n#[inline]\npub fn b() {}\n";
    assert_eq!(findings(text), [alone("b")]);
}

#[test]
fn a_type_its_own_crate_names_is_used() {
    let text = "pub struct A;\nfn f(a: A) {}\npub struct B;\n";
    assert_eq!(findings(text), ["pub struct B: nothing names it"]);
}
