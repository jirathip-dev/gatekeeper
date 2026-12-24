use super::*;
use crate::testing::{Dir, gate};

fn files(dir: &Dir) -> (Vec<(String, String)>, Option<String>) {
    let inputs = read(dir.path(), &*dir.repo).expect("inputs");
    (inputs.files.into_iter().collect(), inputs.commit)
}

fn id(dir: &Dir, path: &str) -> String {
    let entries = dir.repo.entries().expect("entries");
    let entry = entries.into_iter().find(|(p, _)| p == path);
    entry.expect("tracked").1
}

fn file(text: &str) -> String {
    format!("file {}", sha256_hex(text.as_bytes()))
}

#[test]
fn a_clean_tree_is_git_s_blobs_at_its_commit() {
    let dir = Dir::of("inputs-clean", &[("a", "1"), ("b/c", "2")]);
    let head = dir.commit("one");
    let blob = |path: &str| id(&dir, path);
    let want = [("a", blob("a")), ("b/c", blob("b/c"))];
    let want = want.map(|(path, id)| (path.to_owned(), id));
    assert_eq!(files(&dir), (want.to_vec(), Some(head)));
}

#[test]
fn a_changed_file_is_its_bytes_a_staged_or_moved_one_its_blob_and_a_gone_one_nothing() {
    let dir = Dir::of(
        "inputs-dirty",
        &[
            ("changed", "1"),
            ("gone", "2"),
            ("old", "a longer text\n"),
            ("staged", "4"),
        ],
    );
    dir.commit("one");
    dir.write("changed", "11");
    dir.remove("gone");
    std::fs::rename(dir.path().join("old"), dir.path().join("moved")).expect("moved");
    dir.add("old");
    dir.add("moved");
    dir.write("staged", "44");
    dir.add("staged");
    dir.write("é new", "5");
    let blob = |path: &str| id(&dir, path);
    let want = [
        ("changed", file("11")),
        ("moved", blob("moved")),
        ("staged", blob("staged")),
        ("é new", file("5")),
    ];
    let want = want.map(|(path, id)| (path.to_owned(), id));
    assert_eq!(files(&dir), (want.to_vec(), None));
}

#[test]
fn a_gate_s_inputs_are_the_files_it_reads() {
    let dir = Dir::of("inputs-of", &[("a/x", "1"), ("b/x", "2")]);
    dir.commit("one");
    let inputs = read(dir.path(), &*dir.repo).expect("inputs");
    let of = |toml: &str| {
        let gate = gate("local/g", &format!("run = \"x\"\n{toml}"));
        inputs.of(&gate, &[], &Workspace::default())
    };
    let line = |path: &str| format!("{} {path}\n", id(&dir, path));
    let both = [line("a/x"), line("b/x")].concat();
    assert_eq!(of(""), (2, sha256_hex(both.as_bytes())));
    let one = of("paths = [\"a/**\"]\n");
    assert_eq!(one, (1, sha256_hex(line("a/x").as_bytes())));
}
