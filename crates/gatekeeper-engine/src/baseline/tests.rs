use super::*;
use crate::testing::{Dir, gate, lane};

const FILE: &str = ".gatekeeper/baseline/local-a.txt";
const TWO: &str = "[[step]]\ncheck = \"one\"\n[[step]]\nrun = \"x\"\n[[step]]\ncheck = \"two\"\n";
const ONE: &str = "no built-in check `one`";
const OTHER: &str = "no built-in check `two`";

fn listed(lines: &[&str]) -> BTreeSet<String> {
    lines.iter().map(|l| (*l).to_owned()).collect()
}

#[test]
fn a_file_is_its_trimmed_lines_and_blank_ones_are_none() {
    let dir = Dir::of(
        "baseline-read",
        &[("a.txt", " one \n\n\ttwo\n  \n"), ("folder/x", "")],
    );
    let at = |name: &str| read(&dir.path().join(name));
    assert_eq!(at("a.txt").expect("read"), Some(listed(&["one", "two"])));
    assert_eq!(at("none.txt").expect("missing"), None);
    assert!(at("folder").is_err());
}

#[test]
fn a_finding_is_new_unless_listed_and_a_listed_one_not_met_is_stale() {
    let dir = Dir::of("baseline-stale", &[(FILE, "a/x\nb/y\nb/z\n")]);
    let gate = gate("local/a", TWO);
    let mut base = Baseline::load(dir.path(), &gate.id).expect("loads");
    assert_eq!(base.listed().collect::<Vec<_>>(), ["a/x", "b/y", "b/z"]);
    let new = base.unlisted(vec!["b/y".to_owned(), "c/new".to_owned()]);
    assert_eq!(new, ["c/new"]);
    let stale = |projects: &[&str]| -> Vec<String> {
        let projects: Vec<String> = projects.iter().map(|p| (*p).to_owned()).collect();
        base.stale(&projects).cloned().collect()
    };
    assert_eq!(stale(&[]), ["a/x", "b/z"]);
    assert_eq!(stale(&["b"]), ["b/z"]);
    assert_eq!(stale(&["c", "a"]), ["a/x"]);
    assert_eq!(stale(&["c"]), Vec::<String>::new());
}

#[test]
fn a_baseline_lists_every_check_step_s_findings_then_only_shrinks() {
    let dir = Dir::of("baseline-write", &[]);
    let (gate, cx) = (gate("local/a", TWO), lane(&dir));
    let told = || {
        let w = write(&gate, &cx).expect("written");
        assert_eq!((w.path, w.note), (dir.path().join(FILE), None));
        (w.lines, w.unlisted)
    };
    assert_eq!(told(), (2, vec![]));
    assert_eq!(dir.read(FILE), Some(format!("{ONE}\n{OTHER}\n")));
    dir.write(FILE, &format!("gone\n{OTHER}\n"));
    assert_eq!(told(), (1, vec![ONE.to_owned()]));
    assert_eq!(dir.read(FILE), Some(format!("{OTHER}\n")));
    dir.write(FILE, "gone\n");
    assert_eq!(told(), (0, vec![ONE.to_owned(), OTHER.to_owned()]));
    assert_eq!(dir.read(FILE), None);
}

#[test]
fn a_gate_with_no_check_step_has_no_findings_to_list() {
    let dir = Dir::of("baseline-none", &[]);
    let err = write(&gate("local/a", "run = \"x\"\n"), &lane(&dir)).map(|w| w.lines);
    let want = "local/a: no check step, so no findings to list";
    assert_eq!(err.map_err(|e| e.0), Err(want.to_owned()));
}

#[test]
fn an_empty_baseline_leaves_no_file() {
    let dir = Dir::of("baseline-empty", &[]);
    let id = gate("local/a", "run = \"x\"\n").id;
    let w = shrink(dir.path(), &id, BTreeSet::new()).expect("written");
    assert_eq!((w.lines, dir.read(FILE)), (0, None));
}

#[test]
fn several_written_files_are_told_as_one_with_every_unlisted_finding() {
    let root = Path::new("/r");
    let one = |name: &str, lines: usize| Written {
        lines,
        unlisted: vec![format!("new in {name}")],
        ..Written::note(root.join(name), "said")
    };
    let all = Written::join(root, "lists", vec![one("a", 1), one("b", 2)], "none");
    assert_eq!((all.path, all.lines), (root.join("lists"), 3));
    assert_eq!(all.unlisted, ["new in a", "new in b"]);
    assert_eq!(all.note.as_deref(), Some("a: said; b: said"));
    let alone = Written::join(root, "lists", vec![one("a", 1)], "none");
    assert_eq!((alone.path, alone.lines), (root.join("a"), 1));
    let empty = Written::join(root, "lists", vec![], "none");
    assert_eq!(empty.note.as_deref(), Some("none"));
}
