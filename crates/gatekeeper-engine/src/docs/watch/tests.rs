use super::*;

fn change(file: &str, added: bool, text: &str) -> Change {
    Change {
        file: file.into(),
        hunk: 1,
        line: 1,
        added,
        created: false,
        text: text.into(),
    }
}

fn found(diff: &[Change]) -> Vec<String> {
    let config = toml::from_str("watch = [\"src/config.rs\"]").expect("config");
    let doc = |path: &str, class| Doc {
        path: path.into(),
        class,
    };
    let docs = [doc("a.md", Class::Current), doc("old.md", Class::Record)];
    undocumented(&config, &docs, diff)
}

#[test]
fn a_watched_key_that_changes_is_named_by_a_changed_doc_line() {
    let at = |key: &str, how: &str| {
        format!(
            "src/config.rs: `{key}` {how}, but no changed doc line names it (or `no doc: <why>` in the PR body)"
        )
    };
    let key = |added, text| change("src/config.rs", added, text);
    let got = found(&[
        key(true, "    pub cap_secs: Secs,"),
        key(true, "cap_secs: Secs,"),
        key(false, "old_2: u32,"),
        key(true, "in_doc: u32,"),
        key(true, "dry_run: bool,"),
        key(true, "in_record: u32,"),
        key(true, "a::b,"),
        key(true, "Name: u32,"),
        key(true, ": u32,"),
        key(true, "no key"),
        change("src/other.rs", true, "other: u32,"),
        change("a.md", true, "set `in_doc` or `--dry-run`"),
        change("old.md", true, "in_record"),
    ]);
    let want = [
        at("cap_secs", "added"),
        at("old_2", "removed"),
        at("in_record", "added"),
    ];
    assert_eq!(got, want);
}
