use super::*;
use crate::testing::Dir;
use gatekeeper_model::CountName;

const DAY: &str = "2026-07-01";

fn counted(name: CountName, n: u32) -> Counted {
    Counted {
        name,
        n,
        step: 10,
        unit: "lines",
        gate: "core/duplication",
    }
}

fn wrote(dir: &Dir, measured: &[Counted]) -> (String, usize, String) {
    let day = DAY.parse().expect("date");
    let written = ceilings(dir.path(), day, measured, "none").expect("written");
    let path = written.path.strip_prefix(dir.path()).expect("under");
    let note = written.note.expect("note");
    (path.to_string_lossy().into_owned(), written.lines, note)
}

#[test]
fn a_ceiling_is_written_only_when_it_is_lower() {
    let dir = Dir::of("folder-write", &[]);
    let name = CountName::duplication();
    let at = name.dir();
    let file = |n: u32| format!("{at}/{DAY}-{n}.toml");
    let first = wrote(&dir, &[counted(name.clone(), 41)]);
    assert_eq!(first, (file(50), 1, "ceiling 50 (the first)".to_owned()));
    assert_eq!(dir.read(&file(50)).as_deref(), Some("ceiling = 50\n"));
    let said = format!(
        "{name} fits 50, the ceiling is 50 ({}): nothing written",
        file(50)
    );
    let same = wrote(&dir, &[counted(name.clone(), 45)]);
    assert_eq!(same, (at.clone(), 0, said));
    let lower = wrote(&dir, &[counted(name.clone(), 31)]);
    assert_eq!(lower, (file(40), 1, "ceiling 40 (was 50)".to_owned()));
    dir.write(&format!("{at}/README.md"), "ceiling = 1\n");
    let files = read::<u32>(dir.path(), &at).expect("files");
    assert_eq!(files, [(file(40), 40), (file(50), 50)]);
    assert_eq!(lowest(&files), Some(&(file(40), 40)));
}

#[test]
fn several_counts_are_written_and_said_together() {
    let dir = Dir::of("folder-many", &[]);
    let set = |n: &str| CountName::shrink(&n.to_owned().try_into().expect("name"));
    let (a, b) = (set("a"), set("b"));
    let at = |name: &CountName, n: u32| {
        format!("{}/{DAY}-{n}.toml: ceiling {n} (the first)", name.dir())
    };
    let said = format!("{}; {}", at(&a, 10), at(&b, 20));
    let got = wrote(&dir, &[counted(a, 3), counted(b, 13)]);
    assert_eq!(got, ("ci/ratchet".to_owned(), 2, said));
    assert_eq!(
        wrote(&dir, &[]),
        ("ci/ratchet".to_owned(), 0, "none".to_owned())
    );
}

#[test]
fn a_count_is_held_under_the_lowest_ceiling_of_its_folder() {
    let name = CountName::duplication();
    let at = name.dir();
    let files = [
        (&*format!("{at}/a.toml"), "ceiling = 50\n"),
        (&*format!("{at}/b.toml"), "ceiling = 40\n"),
    ];
    let dir = Dir::of("folder-held", &files);
    let held = |n: u32| held(dir.path(), &[counted(name.clone(), n)]).expect("held");
    let note = |n: u32| vec![format!("{name} {n} lines / ceiling 40")];
    assert_eq!(held(35), (vec![], note(35)));
    let over = format!("{name}: 41 lines, over the ceiling 40");
    assert_eq!(held(41), (vec![over], note(41)));
    let empty = Dir::of("folder-none", &[]);
    let first = top(empty.path(), &counted(name, 1)).expect("top");
    assert_eq!(first, (None, "ceiling none".to_owned()));
}

#[test]
fn a_new_ceiling_is_under_the_base_s_and_an_old_one_is_never_edited() {
    let own = |rows: &[(&str, &str)]| -> Vec<(String, String)> {
        let each = rows.iter().map(|(a, b)| ((*a).to_owned(), (*b).to_owned()));
        each.collect()
    };
    let files = |new: u32| [("old".to_owned(), 40), ("new".to_owned(), new)];
    let one_new = own(&[("A", "new")]);
    assert_eq!(broken(&files(39), &one_new, ""), own(&[]));
    for c in [40, 41] {
        let why = format!("ceiling {c} is not under the base's ceiling 40: a ceiling only falls");
        assert_eq!(broken(&files(c), &one_new, ""), own(&[("new", &why)]));
    }
    let touched = own(&[("M", "old"), ("D", "new")]);
    let why = "a ceiling file is never edited or deleted; lower it with a new file; so";
    let want = own(&[("old", why), ("new", why)]);
    assert_eq!(broken(&files(39), &touched, "; so"), want);
}
