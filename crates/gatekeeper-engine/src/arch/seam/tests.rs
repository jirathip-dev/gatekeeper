use super::*;
use crate::testing::Dir;

const SEAMS: &str = "
[[seam]]
name = \"spawn\"
pattern = \"Tool::spawn\"
owner = [\"src/run.rs\", \"src/ru?.go\"]
why = \"one runner\"
[[seam]]
name = \"todo\"
pattern = \"fixme\"
owner = []
paths = [\"docs/**\"]
ignore_case = true
[[seam]]
name = \"soon\"
pattern = \"later\"
owner = []
shadow = true
";

const FILES: [(&str, &str); 5] = [
    ("src/run.rs", "Tool::spawn\n"),
    ("src/run.go", "Tool::spawn\n"),
    ("src/a.rs", "x\nTool::spawn\n// Tool::spawn\nlater\n"),
    ("src/a.txt", "Tool::spawn\n"),
    ("docs/a.md", "// a FIXME\n"),
];

fn found(seams: &str, added: Option<&[Change]>) -> Result<Found> {
    let a = crate::arch::config::parse(seams, "arch.toml").expect("arch");
    let dir = Dir::of(&format!("seam-{}", added.is_some()), &FILES);
    let files = FILES.map(|(f, _)| f.to_owned());
    findings(dir.path(), &a.seam, &files, added)
}

#[test]
fn a_seams_pattern_outside_its_owner_is_found_in_its_paths_or_in_source_files() {
    let got = found(SEAMS, None).expect("found");
    assert_eq!(
        got.gate,
        [
            "seam spawn: src/a.rs:2: use src/run.rs, src/ru?.go: one runner",
            "seam todo: docs/a.md:1: use no module",
        ]
    );
    assert_eq!(got.shadow, ["shadow seam soon: src/a.rs:4: use no module"]);
}

#[test]
fn a_change_is_judged_on_its_added_lines_only() {
    let change = |file: &str, line, added| Change {
        file: file.into(),
        hunk: 1,
        line,
        added,
        created: false,
        text: "Tool::spawn".into(),
    };
    let diff = [
        change("src/b.go", 7, true),
        change("src/b.go", 8, false),
        change("src/run.rs", 9, true),
    ];
    let got = found(SEAMS, Some(&diff)).expect("found");
    let want = "seam spawn: src/b.go:7: use src/run.rs, src/ru?.go: one runner";
    assert_eq!((got.gate, got.shadow), (vec![want.to_owned()], vec![]));
}

#[test]
fn a_seam_with_a_bad_pattern_or_an_owner_that_is_no_file_is_an_error() {
    let one = |pattern: &str, owner: &str| {
        let seam =
            format!("[[seam]]\nname = \"a\"\npattern = \"{pattern}\"\nowner = [\"{owner}\"]\n");
        found(&seam, Some(&[])).map(|_| ()).map_err(|e| e.0)
    };
    let err = one("(", "src/run.rs").expect_err("pattern");
    assert_eq!(err, "seam `a`: bad pattern `(`: an unclosed `(`");
    let err = one("x", "src/gone.rs").expect_err("owner");
    assert_eq!(err, "seam `a`: owner `src/gone.rs` matches no file");
    assert_eq!(one("x", "src/run.rs"), Ok(()));
}
