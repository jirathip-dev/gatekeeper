use super::*;

fn commit(parents: &[&str], body: &str) -> Commit {
    Commit {
        sha: "c".to_owned(),
        parents: parents.iter().map(|p| (*p).to_owned()).collect(),
        body: body.to_owned(),
    }
}

#[test]
fn a_subject_is_the_first_paragraph_on_one_line() {
    let subject = |body: &str| commit(&[], body).subject();
    assert_eq!(subject("one"), "one");
    assert_eq!(subject("\n \none  \ntwo\n\nthe body\n"), "one two");
    assert_eq!(subject(""), "");
}

#[test]
fn a_merge_has_more_than_one_parent() {
    let merge = |parents: &[&str]| commit(parents, "one").merge();
    assert_eq!(
        [merge(&[]), merge(&["a"]), merge(&["a", "b"])],
        [false, false, true]
    );
    assert!(merge(&["a", "b", "c"]));
}
