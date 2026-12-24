use super::*;
use crate::docs::scope::Class;
use crate::testing::Dir;

fn doc() -> Doc {
    Doc {
        path: "docs/a.md".into(),
        class: Class::Current,
    }
}

fn text(spans: &[&str], links: &[&str]) -> Text {
    let own = |all: &[&str]| all.iter().map(|s| (*s).to_owned()).collect();
    Text {
        spans: own(spans),
        links: own(links),
    }
}

#[test]
fn a_link_is_read_from_its_docs_own_folder() {
    let dir = Dir::of("doc-links", &[("docs/b.md", ""), ("c.md", "")]);
    let links = text(&[], &["b.md", "../c.md", "c.md"]);
    let want = ["docs/a.md: link `c.md` does not exist"];
    assert_eq!(broken_links(dir.path(), &doc(), &links), want);
}

#[test]
fn a_path_like_span_under_a_real_folder_exists_and_holds_its_line() {
    let files = [
        ("src/a.rs", "1\n2\n3\n"),
        ("README.md", "1\n"),
        ("docs/a.md", ""),
        (".gitignore", "src/out\n"),
    ];
    let dir = Dir::of("doc-paths", &files);
    crate::runner::ok("git", &["init", "-q"], dir.path()).expect("git");
    let none = |s: &str| format!("docs/a.md: `{s}`: no such path");
    let short = |s: &str, n| format!("docs/a.md: `{s}`: src/a.rs has fewer than {n} lines");
    for good in [
        "src/a.rs",
        "./src/a.rs",
        "src/",
        "src/a.rs:3",
        "src/a.rs:2-9",
        "README.md:1",
        "gone.md",
        "other/a.rs",
        "/src/a.rs",
        "src/out",
        "src/*.rs",
        "src/<name>",
        "src/a b",
        "src::a/b",
        "src://a",
        "src/a::3",
        "src/a://b:3",
        "src/gone.rs:x",
        "../src/a.rs",
    ] {
        let got = stale(dir.path(), &[], &doc(), &text(&[good], &[]));
        assert_eq!(got, Vec::<String>::new(), "{good}");
    }
    let spans = [
        "src/gone.rs",
        "src/a.rs:4",
        "src/gone.rs:1",
        "../src/no.rs",
        "src/skip",
    ];
    let skip = [Glob::try_from("src/skip".to_owned()).expect("glob")];
    assert_eq!(
        stale(dir.path(), &skip, &doc(), &text(&spans, &[])),
        [
            none("src/gone.rs"),
            short("src/a.rs:4", 4),
            none("src/gone.rs:1"),
            none("../src/no.rs")
        ]
    );
    assert_eq!(
        stale(dir.path(), &[], &doc(), &text(&["gone.md:1"], &[])),
        Vec::<String>::new()
    );
}
