use super::*;
use crate::testing::Dir;

const FILE: &str = ".drover/arch-baseline.txt";
const RULES: &str = "
[[layer]]
name = \"model\"
paths = [\"model/**\"]
[[layer]]
name = \"web\"
paths = [\"web/**\"]
mods = [\"web\"]
[[size]]
paths = [\"model/**\"]
max_file_lines = 2
";

fn repo(name: &str) -> Dir {
    let files = [
        (config::PATH, RULES),
        ("model/a.rs", "use web::A;\n2\n3\n"),
        ("model/b.rs", "1\n2\n3\n4\n"),
    ];
    Dir::of(&format!("arch-baseline-{name}"), &files)
}

#[test]
fn a_list_reads_its_sizes_and_crossings() {
    let l = parse("  a.rs 7\na.rs:f 9\nb.rs -> web\nnonsense\nc d\n");
    let sizes = [("a.rs", 7), ("a.rs:f", 9)].map(|(k, n)| (k.to_owned(), n));
    assert_eq!(l.sizes, BTreeMap::from(sizes));
    assert_eq!(l.crossings, BTreeSet::from(["b.rs -> web".to_owned()]));
}

#[test]
fn a_first_baseline_lists_today_and_reads_back() {
    let dir = repo("first");
    let w = write(dir.path()).expect("written");
    assert_eq!((w.lines, w.unlisted), (3, vec![]));
    let want = "model/a.rs 3\nmodel/b.rs 4\nmodel/a.rs -> web\n";
    assert_eq!(dir.read(FILE).as_deref(), Some(want));
    let back = read(dir.path(), FILE);
    assert_eq!((back.sizes.len(), back.crossings.len()), (2, 1));
}

#[test]
fn a_later_baseline_only_shrinks_and_names_what_it_did_not_list() {
    let dir = repo("later");
    dir.write(
        FILE,
        "model/a.rs 9\nmodel/b.rs 3\nmodel/gone.rs 5\nmodel/gone.rs -> web\n",
    );
    let w = write(dir.path()).expect("written");
    assert_eq!(w.lines, 2);
    assert_eq!(w.unlisted, ["model/b.rs 4", "model/a.rs -> web"]);
    assert_eq!(
        dir.read(FILE).as_deref(),
        Some("model/a.rs 3\nmodel/b.rs 3\n")
    );
    dir.write(FILE, "model/b.rs 4\nmodel/a.rs -> web\n");
    let w = write(dir.path()).expect("written");
    assert_eq!((w.lines, w.unlisted), (2, vec!["model/a.rs 3".to_owned()]));
}

#[test]
fn an_empty_baseline_has_no_file_and_no_arch_file_has_no_baseline() {
    let dir = repo("empty");
    dir.write("model/a.rs", "1\n");
    dir.write("model/b.rs", "1\n");
    assert_eq!(write(dir.path()).expect("nothing").lines, 0);
    dir.write(FILE, "model/a.rs 3\n");
    assert_eq!(write(dir.path()).expect("nothing left").lines, 0);
    assert_eq!(dir.read(FILE), None);
    let bare = Dir::of("arch-baseline-bare", &[]);
    assert!(write(bare.path()).is_err());
}
