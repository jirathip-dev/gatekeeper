use super::*;
use crate::testing::{Dir, lane};
use std::cell::OnceCell;

const KEY: &str = "lib/cli.rs: `depth` added, but no changed doc line names it (or `no doc: <why>` in the PR body)";
const SKIP: &str =
    "; watched-key check skipped: head `release/2` matches watch_skip_heads `release/*`";

fn checked(dir: &Dir, head: &str, body: &str) -> (Vec<String>, String) {
    dir.write("body", body);
    let mut cx = lane(dir);
    cx.config.docs = toml::from_str("watch = [\"lib/**\"]\nwatch_skip_heads = [\"release/*\"]")
        .expect("docs config");
    cx.base = Some(dir.git(&["rev-parse", "HEAD"]));
    cx.facts.head_ref = Some(head.to_owned());
    cx.pr_body = Some(dir.path().join("body"));
    let note = OnceCell::new();
    let found = run(&cx.check(dir.path(), &note, &[])).expect("ran");
    (found, note.into_inner().expect("note"))
}

fn repo(name: &str) -> Dir {
    let files = [
        ("lib/cli.rs", "pub struct Cli {\n}\n"),
        ("docs/a.md", "words\n"),
    ];
    let dir = Dir::of(name, &files);
    dir.commit("base");
    dir.write("lib/cli.rs", "pub struct Cli {\n    pub depth: u8,\n}\n");
    dir
}

#[test]
fn bug_169_a_listed_head_skips_the_watched_key_check_and_no_other() {
    let dir = repo("docs-169");
    let (found, note) = checked(&dir, "feature", "words");
    assert_eq!(found, [KEY]);
    assert_eq!(note, "docs: 1 files, 1 findings");
    let (found, note) = checked(&dir, "release/2", "words");
    assert_eq!(found, [""; 0]);
    assert_eq!(note, format!("docs: 1 files, 0 findings{SKIP}"));
    dir.write("docs/a.md", "see `lib/gone.rs`\n");
    let (found, _) = checked(&dir, "release/2", "words");
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].contains("lib/gone.rs"), "{found:?}");
}

#[test]
fn bug_171_a_skipped_watched_key_check_is_noted_with_a_no_doc_line_too() {
    let dir = repo("docs-171");
    let (found, note) = checked(&dir, "release/2", "no doc: a release");
    assert_eq!(found, [""; 0]);
    assert_eq!(note, format!("docs: 1 files, 0 findings{SKIP}"));
    let (found, note) = checked(&dir, "feature", "no doc: a rename");
    assert_eq!(found, [""; 0]);
    assert_eq!(note, "docs: 1 files, 0 findings");
}
