use super::*;
use crate::testing::Dir;
use gatekeeper_model::Config;

fn why(touched: &[Touched]) -> Vec<(&str, &str, &str)> {
    let each = touched.iter();
    each.map(|t| (t.file.as_str(), t.count.as_str(), t.why.as_str()))
        .collect()
}

const SHRINK: &str = "[[shrink.list]]\nname = \"old\"\nglobs = [\"a/**\", \"b/**\"]\nexclude = [\"a/x/**\"]\nlist = \"ci/old.txt\"\n[[shrink.count]]\nname = \"todo\"\nrun = \"wc -l\"\n";

fn touched_in(dir: &Dir, base: &str, now: &str) -> Result<Vec<Touched>> {
    let table: toml::Table = toml::from_str(now).expect("config");
    let shrink = table.get("shrink").cloned();
    let config = Config {
        shrink: shrink.map_or_else(ShrinkConfig::default, |s| s.try_into().expect("shrink")),
        ..Config::default()
    };
    dir.checked(config, |cx| shrink_touched(cx, base))
}

fn plain<T>(dir: &Dir, f: impl FnOnce(&Cx) -> T) -> T {
    dir.checked(Config::default(), f)
}

fn shrunk(dir: &Dir, base: &str, now: &str) -> Vec<(String, String)> {
    let got = touched_in(dir, base, now).expect("touched");
    let each = got
        .iter()
        .map(|t| (t.file.clone(), format!("{}: {}", t.count, t.why)));
    each.collect()
}

fn shrink_repo(name: &str) -> (Dir, String) {
    let dir = Dir::of(
        name,
        &[(config::PATH, SHRINK), ("ci/old.txt", "a/1\na/2\n")],
    );
    let base = dir.commit("base");
    (dir, base)
}

#[test]
fn a_shrink_set_that_loosens_is_touched() {
    let (dir, base) = shrink_repo("change-shrink");
    let config = |why: &str| (config::PATH.to_owned(), why.to_owned());
    assert_eq!(shrunk(&dir, &base, SHRINK), []);
    let wider = SHRINK
        .replace("\"b/**\"]", "\"b/**\", \"c/**\"]")
        .replace("[\"a/x/**\"]", "[]");
    assert_eq!(shrunk(&dir, &base, &wider), []);
    let gone = "shrink-old: [[shrink.list]] `old` was removed or renamed; a list only shrinks";
    let uncounted =
        "shrink-todo: [[shrink.count]] `todo` was removed or renamed; a count only falls";
    assert_eq!(shrunk(&dir, &base, ""), [config(gone), config(uncounted)]);
    let narrow = SHRINK.replace(", \"b/**\"]", "]");
    let said = "shrink-old: [[shrink.list]] `old` narrowed globs; a list only shrinks";
    assert_eq!(shrunk(&dir, &base, &narrow), [config(said)]);
    let wide = SHRINK.replace("\"a/x/**\"]", "\"a/x/**\", \"b/x/**\"]");
    let said = "shrink-old: [[shrink.list]] `old` widened exclude; a list only shrinks";
    assert_eq!(shrunk(&dir, &base, &wide), [config(said)]);
    let count = SHRINK.replace("wc -l", "echo 0");
    let said = "shrink-todo: [[shrink.count]] `todo` changed its command; a count only falls";
    assert_eq!(shrunk(&dir, &base, &count), [config(said)]);
}

#[test]
fn a_line_added_to_a_shrink_list_is_touched() {
    let (dir, base) = shrink_repo("change-list");
    let list = |why: &str| {
        (
            "ci/old.txt".to_owned(),
            format!("shrink-old: {why}; a list only shrinks"),
        )
    };
    dir.write("ci/old.txt", "a/2\n");
    assert_eq!(shrunk(&dir, &base, SHRINK), []);
    dir.write("ci/old.txt", "a/1\na/3\n");
    assert_eq!(shrunk(&dir, &base, SHRINK), [list("1 line added")]);
    dir.write("ci/old.txt", "a/3\na/4\n");
    assert_eq!(shrunk(&dir, &base, SHRINK), [list("2 lines added")]);
    dir.remove("ci/old.txt");
    assert_eq!(shrunk(&dir, &base, SHRINK), []);
    dir.write("ci/old.txt/a", "");
    assert!(touched_in(&dir, &base, SHRINK).is_err());
}

#[test]
fn only_a_file_is_read_from_a_revision() {
    let dir = Dir::of("change-blob", &[("a/b.txt", "text\n")]);
    let base = dir.commit("base");
    let at = |path: &str| dir.repo.blob(&base, path).expect("read");
    assert_eq!(at("a/b.txt").as_deref(), Some("text\n"));
    assert_eq!(at("a"), None);
    assert_eq!(at("a/c.txt"), None);
    let none = touched_in(&dir, &base, "");
    assert!(none.expect("no config at the base").is_empty());
}

#[test]
fn a_baseline_grows_by_its_new_lines_only() {
    let list = |name: &str| format!(".gatekeeper/baseline/{name}");
    let dir = Dir::of(
        "change-grown",
        &[
            (&list("rust-dead-code.txt"), "a.rs: one\nb.rs: two\n"),
            (&list("rust-moved.txt"), "a.rs: fn one\n"),
            (&list("ts-shrunk.txt"), "a\nb\n"),
        ],
    );
    let base = dir.commit("base");
    dir.write(
        &list("rust-dead-code.txt"),
        "a.rs: one\nb.rs: two\nc.rs: three\nd.rs: four\n",
    );
    dir.write(&list("rust-moved.txt"), "b.rs: fn one\n");
    dir.write(&list("ts-shrunk.txt"), "a\n");
    dir.write(&list("core-new.txt"), "a\n");
    dir.write(&list("core-notes.md"), "a\n");
    dir.write(&list("local-own.txt"), "a\n");
    dir.commit("grow");
    let grown = plain(&dir, |cx| grown(cx, &base)).expect("grown");
    let each: Vec<_> = grown
        .into_iter()
        .map(|g| g.touched())
        .map(|t| (t.file, t.count, t.why))
        .collect();
    let want = |file: &str, gate: &str, added: &str| {
        let why = format!("{added} added; a list only shrinks");
        (list(file), gate.to_owned(), why)
    };
    assert_eq!(
        each,
        [
            want("core-new.txt", "core/new", "1 line"),
            want("rust-dead-code.txt", "rust/dead-code", "2 lines"),
        ]
    );
}

#[test]
fn a_moved_pin_and_the_branch_s_messages_are_read_from_the_repo() {
    let dir = Dir::of("change-pin", &[(config::PATH, "pin = \"checkout\"\n")]);
    let base = dir.commit("base");
    dir.write(config::PATH, "pin = \"checkout\"\npacks = []\n");
    dir.commit("first\n\nbody");
    assert!(!plain(&dir, |cx| pin_moved(cx, &base)));
    dir.write(config::PATH, "pin = \"other\"\n");
    assert!(plain(&dir, |cx| pin_moved(cx, &base)));
    assert_eq!(
        plain(&dir, |cx| bodies(cx, &base)).expect("log").trim(),
        "first\n\nbody"
    );
}

#[test]
fn a_ceiling_folder_takes_only_a_new_lower_file() {
    let ceiling = |n: u32| format!("ceiling = {n}\n");
    let dir = Dir::of(
        "change-ceiling",
        &[
            ("ci/ratchet/dup.d/a.toml", &ceiling(60)),
            ("ci/ratchet/dup.d/b.toml", &ceiling(50)),
            ("ci/ratchet/pubs.d/a.toml", &ceiling(9)),
            ("ci/ratchet/README.md", "words\n"),
        ],
    );
    let base = dir.commit("base");
    let now = || plain(&dir, |cx| touched(cx, &base)).expect("touched");
    dir.write("ci/ratchet/README.md", "more words\n");
    dir.write("ci/ratchet/dup.d/c.toml", &ceiling(49));
    dir.write("ci/ratchet/new.d/a.toml", &ceiling(5));
    dir.commit("lower");
    assert_eq!(why(&now()), []);
    dir.write("ci/ratchet/dup.d/d.toml", &ceiling(55));
    dir.write("ci/ratchet/dup.d/e.toml", &ceiling(50));
    dir.write("ci/ratchet/pubs.d/a.toml", &ceiling(8));
    dir.commit("higher");
    let over = |n| format!("ceiling {n} is not under the base's ceiling 50: a ceiling only falls");
    let edited = "a ceiling file is never edited or deleted; lower it with a new file";
    assert_eq!(
        why(&now()),
        [
            ("ci/ratchet/dup.d/d.toml", "dup", over(55).as_str()),
            ("ci/ratchet/dup.d/e.toml", "dup", over(50).as_str()),
            ("ci/ratchet/pubs.d/a.toml", "pubs", edited),
        ]
    );
}

#[test]
fn a_law_holds_itself_its_files_and_its_place_in_the_config() {
    let law = |glob: &str| format!("about = \"a\"\n[law]\nholds = [\"{glob}\"]\n");
    let dir = Dir::of(
        "change-laws",
        &[
            (".gatekeeper/gates/one.toml", &law("held/**")),
            (".gatekeeper/gates/two.toml", &law("other/**")),
            (".gatekeeper/gates/off.toml", &law("none/**")),
            (".gatekeeper/gates/plain.toml", "about = \"no law\"\n"),
            (config::PATH, "[off]\n\"local/off\" = \"why\"\n"),
            ("held/a", "1\n"),
            ("free/a", "1\n"),
        ],
    );
    let base = dir.commit("base");
    let now = || {
        let got = plain(&dir, |cx| laws(cx, &base, &base)).expect("laws");
        got.into_iter()
            .map(|c| (c.file, c.why, c.law))
            .collect::<Vec<_>>()
    };
    let hit = |file: &str, why: &str, law: &str| (file.to_owned(), why.to_owned(), law.to_owned());
    dir.write("held/new", "1\n");
    dir.write("free/a", "2\n");
    dir.write(".gatekeeper/gates/plain.toml", "about = \"still no law\"\n");
    dir.commit("free");
    assert_eq!(now(), []);
    dir.write("held/a", "2\n");
    dir.write(".gatekeeper/gates/two.toml", &law("others/**"));
    dir.write(
        config::PATH,
        "[off]\n\"local/off\" = \"why\"\n\"local/two\" = \"why\"\n",
    );
    dir.commit("break");
    assert_eq!(
        now(),
        [
            hit("held/a", "held by law local/one", "local/one"),
            hit(".gatekeeper/gates/two.toml", "a law changed", "local/two"),
            hit(config::PATH, "[off] names law local/two", "local/two"),
        ]
    );
}
