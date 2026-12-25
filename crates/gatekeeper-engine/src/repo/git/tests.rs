use super::*;
use crate::testing::Dir;

fn real(name: &str) -> (Dir, Git) {
    let dir = Dir::of(name, &[(" lead", "1"), ("in/b", "2")]);
    let git = Git::at(dir.path());
    (dir, git)
}

fn commit(git: &Git, message: &str) -> String {
    git.add("").expect("add");
    git.save(message, false).expect("commit")
}

#[test]
fn the_real_git_tells_a_base_and_a_branch() {
    let (_dir, git) = real("git-base");
    assert!(git.merge_base(&["origin/main", "HEAD"]).is_err());
    assert_eq!(git.branch(), None);
    assert!(!git.is_top());
    git.init("work").expect("init");
    assert!(git.is_top());
    let base = commit(&git, "one");
    git.point("refs/remotes/origin/main", Some("HEAD"))
        .expect("point");
    commit(&git, "two");
    assert_eq!(git.merge_base(&["origin/main", "HEAD"]).ok(), Some(base));
    assert!(git.merge_base(&["origin/other", "HEAD"]).is_err());
    assert_eq!(git.branch().as_deref(), Some("work"));
    git.git(&["checkout", "-q", "--detach"]).expect("detach");
    assert_eq!(git.branch(), None);
}

#[test]
fn the_real_git_tells_a_head_only_for_the_whole_of_a_clean_tree() {
    let (dir, git) = real("git-head");
    assert_eq!(git.clean_head(), None);
    git.init("main").expect("init");
    let head = commit(&git, "one");
    assert_eq!(git.clean_head(), Some(head));
    assert_eq!(Git::at(&dir.path().join("in")).clean_head(), None);
    dir.write("new", "");
    assert_eq!(git.clean_head(), None);
}

#[test]
fn the_real_git_s_first_row_and_last_line_reach_a_check_whole() {
    let (dir, git) = real("git-whole");
    git.init("main").expect("init");
    let base = commit(&git, "one");
    dir.write(" lead", "2\n\n");
    let row = (" M".to_owned(), " lead".to_owned());
    assert_eq!(git.status().expect("status"), [row]);
    commit(&git, "two");
    assert_eq!(git.show("HEAD", " lead").as_deref(), Some("2\n\n"));
    assert_eq!(git.show(&base, " lead").as_deref(), Some("1"));
}

#[test]
fn the_real_git_lists_a_submodule_s_files_only_from_inside_it() {
    let (dir, git) = real("git-inside");
    git.init("main").expect("init");
    dir.write("rust/.gitignore", "made\n");
    dir.write("rust/src/lib.rs", "");
    dir.write("rust/made", "");
    let inner = Git::at(&dir.path().join("rust"));
    inner.init("main").expect("init");
    commit(&inner, "inner");
    commit(&git, "outer");
    dir.write("rust/new", "");
    let on = |list: Result<Vec<String>>| {
        let mut list = list.expect("files");
        list.sort();
        list
    };
    assert_eq!(on(git.files(Files::Both)), [" lead", "in/b", "rust"]);
    assert_eq!(on(git.inside("rust")), [".gitignore", "new", "src/lib.rs"]);
    assert_eq!(on(git.inside("in")), ["b"]);
    assert_eq!(on(git.inside("")), on(git.files(Files::Both)));
}

#[test]
fn the_real_git_s_blob_is_a_file_and_never_a_folder() {
    let (_dir, git) = real("git-blob");
    git.init("main").expect("init");
    commit(&git, "one");
    let blob = |path: &str| git.blob("HEAD", path).expect("asked");
    assert_eq!(blob("in/b").as_deref(), Some("2"));
    assert_eq!(blob("in"), None);
    assert_eq!(blob("no"), None);
}
