use super::*;
use crate::testing::Dir;

#[test]
fn a_change_is_what_git_says_was_added_deleted_modified_or_is_new() {
    let dir = Dir::of(
        "scope-changed",
        &[
            ("gone", "1"),
            ("same", "2"),
            ("told", "3"),
            (".gitignore", "junk\n"),
        ],
    );
    let base = dir.commit("one");
    dir.remove("gone");
    dir.write("told", "4");
    dir.write("staged", "5");
    dir.git(&["add", "staged"]);
    dir.write("new/file", "6");
    dir.write("junk", "7");
    let changes = changed(dir.path(), &base).expect("changed");
    let told: Vec<_> = changes.iter().map(|c| (c.path.as_str(), c.kind)).collect();
    let want = [
        ("gone", ChangeKind::Deleted),
        ("new/file", ChangeKind::Added),
        ("staged", ChangeKind::Added),
        ("told", ChangeKind::Modified),
    ];
    assert_eq!(told, want);
}
