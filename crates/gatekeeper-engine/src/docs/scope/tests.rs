use super::*;
use crate::testing::Dir;

const CONFIG: &str = "
also = [\"notes/*.txt\"]
generated = [\"gen/**\"]
[records]
\"docs/old/**\" = \"history\"
\"docs/none/**\" = \"nothing\"
[written]
\"skill/hand.md\" = \"by hand\"
\"skill/none.md\" = \"nothing\"
";

#[test]
fn each_doc_has_its_class_and_an_excuse_that_matches_none_is_named() {
    let files = [
        "README.md",
        ".drover/a.md",
        "docs/a.md",
        "docs/a.txt",
        "docs/design/b.md",
        "docs/old/c.md",
        "gen/d.md",
        "notes/e.txt",
        "skill/f.md",
        "skill/hand.md",
        "src/g.md",
    ];
    let dir = Dir::of("doc-scope", &files.map(|f| (f, "")));
    let config: DocsConfig = toml::from_str(CONFIG).expect("config");
    let got = docs(dir.path(), &config);
    let rows: Vec<String> = got
        .iter()
        .map(|d| {
            let class = match d.class {
                Class::Record => "record",
                Class::AgentText => "agent",
                Class::Current => "current",
            };
            format!("{} {class}", d.path)
        })
        .collect();
    assert_eq!(
        rows,
        [
            ".drover/a.md current",
            "README.md current",
            "docs/a.md current",
            "docs/design/b.md record",
            "docs/old/c.md record",
            "gen/d.md agent",
            "notes/e.txt current",
            "skill/f.md agent",
            "skill/hand.md current",
        ]
    );
    let none = |t: &str, g: &str| format!("[docs.{t}] `{g}` matches no file");
    let want = [
        none("records", "docs/none/**"),
        none("written", "skill/none.md"),
    ];
    assert_eq!(unmatched(&config, &got), want);
}

#[test]
fn agent_text_is_listed_as_generated_and_other_docs_need_not_be() {
    let doc = |path: &str, class| Doc {
        path: path.into(),
        class,
    };
    let docs = [
        doc("skill/a.md", Class::AgentText),
        doc("skill/b.md", Class::AgentText),
        doc("README.md", Class::Current),
    ];
    let listed = [Glob::try_from("skill/a.md".to_owned()).expect("glob")];
    let want = ["skill/b.md: agent text is not listed as generated"];
    assert_eq!(unlisted(&docs, &listed), want);
}
