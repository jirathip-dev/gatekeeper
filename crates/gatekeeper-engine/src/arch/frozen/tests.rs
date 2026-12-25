use super::*;
use crate::testing::Dir;

const DIFF: &str = "diff --git a/list.txt b/list.txt
index 1..2 100644
--- a/list.txt
+++ b/list.txt
@@ -3 +3,2 @@ head
-old
+new
+more
@@ -10,2 +11 @@
-gone
--- twice
+++ kept
diff --git a/new.txt b/new.txt
new file mode 100644
--- /dev/null
+++ b/new.txt
@@ -0,0 +1 @@
+first
diff --git a/list.txt b/list.txt
--- a/list.txt
+++ b/list.txt
@@ -20,0 +22 @@
+last
";

#[test]
fn a_diff_reads_into_its_lines_each_with_its_file_hunk_and_number() {
    let got = changes(DIFF);
    let rows: Vec<_> = got
        .iter()
        .map(|c| {
            (
                c.file.as_str(),
                c.hunk,
                c.line,
                c.added,
                c.created,
                c.text.as_str(),
            )
        })
        .collect();
    assert_eq!(
        rows,
        [
            ("list.txt", 1, 3, false, false, "old"),
            ("list.txt", 1, 3, true, false, "new"),
            ("list.txt", 1, 4, true, false, "more"),
            ("list.txt", 2, 10, false, false, "gone"),
            ("list.txt", 2, 11, false, false, "-- twice"),
            ("list.txt", 2, 11, true, false, "++ kept"),
            ("new.txt", 3, 1, true, true, "first"),
            ("list.txt", 4, 22, true, false, "last"),
        ]
    );
}

fn arch(text: &str) -> Arch {
    crate::arch::config::parse(text, "arch.toml").expect("arch")
}

#[test]
fn a_line_added_to_a_frozen_file_fails_and_an_edited_created_or_collected_one_does_not() {
    let frozen = [Glob::try_from("*.txt".to_owned()).expect("glob")];
    let at = |a: &Arch| adds(a, &frozen, &changes(DIFF));
    let line = |n, text| {
        format!(
            "list.txt:{n}: `{text}` added to a frozen list: add one file per entry in a `[[collect]]` folder instead"
        )
    };
    assert_eq!(at(&arch("")), [line(4, "more"), line(22, "last")]);
    let two = arch("[[collect]]\ndir = \"a/\"\n[[collect]]\ndir = \"b\"\nglob = \"*.md\"\n");
    let first = at(&two).into_iter().next().unwrap_or_default();
    assert!(first.ends_with("in `a/*` or `b/*.md` instead"), "{first}");
    let collected = Change {
        file: "a/x".into(),
        hunk: 1,
        line: 1,
        added: true,
        created: false,
        text: "x".into(),
    };
    let every = [Glob::try_from("**".to_owned()).expect("glob")];
    assert_eq!(adds(&two, &every, &[collected]), Vec::<String>::new());
}

#[test]
fn the_frozen_list_and_the_diff_are_read_against_the_base() {
    let dir = Dir::of("frozen", &[("a.txt", "one\n")]);
    let unlisted = dir.commit("no arch file");
    assert_eq!(at_base(&*dir.repo, &unlisted).expect("none"), []);
    dir.write(PATH, "frozen = [\"a.txt\"]\n");
    let base = dir.commit("frozen");
    dir.write(PATH, "nonsense");
    let bad = dir.commit("bad");
    dir.write("a.txt", "one\ntwo\n");
    let frozen = at_base(&*dir.repo, &base).expect("list");
    assert_eq!(frozen, [Glob::try_from("a.txt".to_owned()).expect("glob")]);
    let err = at_base(&*dir.repo, &bad).expect_err("bad").0;
    assert!(err.starts_with(&format!("parsing {bad}:{PATH}: ")), "{err}");
    let got = diff(&*dir.repo, &bad).expect("diff");
    let rows: Vec<_> = got.iter().map(|c| (c.line, c.text.as_str())).collect();
    assert_eq!(rows, [(2, "two")]);
}
