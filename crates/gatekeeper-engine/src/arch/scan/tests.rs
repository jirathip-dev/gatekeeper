use super::*;
use crate::testing::Dir;

fn arch(text: &str) -> Arch {
    crate::arch::config::parse(text, "arch.toml").expect("arch")
}

fn scanned(name: &str, a: &Arch, listed: &Listed, files: &[(&str, &str)]) -> Scan {
    let dir = Dir::of(&format!("scan-{name}"), files);
    scan(dir.path(), a, listed)
}

fn owned(all: &[&str]) -> Vec<String> {
    all.iter().map(|s| (*s).to_owned()).collect()
}

#[test]
fn a_rust_line_names_its_paths_and_each_item_of_a_braced_use() {
    assert_eq!(rust_targets("use a::b;"), ["a::b"]);
    assert_eq!(
        rust_targets("let x = a::b(c::d_1::E);"),
        ["a::b", "c::d_1::E"]
    );
    let braced = rust_targets("use a::b::{c, d::e, }");
    assert_eq!(braced, ["a::b::", "d::e", "a::b::c", "a::b::d::e"]);
    assert_eq!(rust_targets("let x = 1;"), Vec::<String>::new());
}

#[test]
fn a_ts_line_names_the_file_its_import_resolves_to() {
    for (line, want) in [
        ("import { a } from './b'", "web/src/b"),
        ("import { a } from \"../b/c\"", "web/b/c"),
        ("export * from `./b`", "web/src/b"),
        ("const a = await import('./b')", "web/src/b"),
        ("const a = require( '../../b')", "b"),
        ("import './b'", "web/src/b"),
        ("import a from 'react'", "react"),
    ] {
        assert_eq!(targets("web/src/a.ts", line), [want], "{line}");
    }
    for line in ["const a = 1", "copied from here"] {
        assert_eq!(targets("web/src/a.ts", line), Vec::<String>::new());
    }
    assert_eq!(targets("src/a.rs", "use b::c;"), ["b::c"]);
}

#[test]
fn a_function_spans_its_first_line_to_the_brace_at_its_own_indent() {
    let at = |text: &str, ext| fns(&text.lines().collect::<Vec<_>>(), ext);
    let one = |name: &str, from, n| vec![(name.to_owned(), from, n)];
    let rust = "\npub fn a_1(\n) {\n    b(|| {\n    });\n}\n";
    assert_eq!(at(rust, "rs"), one("a_1", 2, 5));
    let nested = "impl A {\n    fn b() {\n        c();\n    }\n}\n";
    assert_eq!(at(nested, "rs"), one("b", 2, 3));
    assert_eq!(at("fn a();\nfn b() {}\n// often fn\n}", "rs"), vec![]);
    assert_eq!(at("often_fn a() {\n}", "rs"), vec![]);
    assert_eq!(at("fn a() {\n", "rs"), vec![]);
    assert_eq!(at("func a() {\n}", "swift"), one("a", 1, 2));
    assert_eq!(at("export function a() {\n}", "ts"), one("a", 1, 2));
    assert_eq!(at("export const a = () => {\n}", "tsx"), one("a", 1, 2));
    assert_eq!(at("const a = () => {\n}", "ts"), one("a", 1, 2));
    assert_eq!(at("const a = 1\n}", "ts"), vec![]);
    assert_eq!(at("const a = () => {\n}", "rs"), vec![]);
    assert_eq!(at("fn a() {\n}", "go"), vec![]);
}

const LAYERS: &str = "
[[layer]]
name = \"model\"
paths = [\"model/**\"]
mods = [\"model\"]
[[layer]]
name = \"engine\"
paths = [\"engine/**\"]
exclude = [\"engine/free.rs\"]
mods = [\"engine\"]
may_use = [\"model\"]
[[layer]]
name = \"web\"
paths = [\"web/**\"]
";

#[test]
fn a_layer_uses_itself_and_its_may_use_and_a_listed_crossing_passes() {
    let files = [
        (
            "engine/a.rs",
            "use model::A;\nuse engine::B;\nuse models::C;\n",
        ),
        ("engine/free.rs", "use web::A;\n"),
        (
            "model/a.rs",
            "// use engine::A;\nuse engine::A;\nuse engine;\n",
        ),
        ("model/b.ts", "import '../web/c'\nimport 'engine/x'\n"),
        ("model/c.go", "use engine::A;\n"),
        ("web/c/index.ts", "const a = 1\n"),
    ];
    let got = scanned("layers", &arch(LAYERS), &Listed::default(), &files);
    assert_eq!(
        got.bad,
        [
            "model/a.rs:2: layer `model` uses `engine` (engine::A); its may_use is []",
            "model/b.ts:1: layer `model` uses `web` (web/c); its may_use is []",
            "model/b.ts:2: layer `model` uses `engine` (engine/x); its may_use is []",
        ]
    );
    let crossed = [
        "model/a.rs -> engine",
        "model/b.ts -> engine",
        "model/b.ts -> web",
    ];
    assert_eq!(got.crossed, BTreeSet::from(crossed.map(str::to_owned)));
    assert_eq!(got.files.len(), 6);
    let listed = Listed {
        crossings: got.crossed,
        ..Listed::default()
    };
    let got = scanned("listed", &arch(LAYERS), &listed, &files);
    assert_eq!((got.bad, got.crossed), (vec![], listed.crossings));
}

#[test]
fn a_ban_reads_its_paths_but_not_its_exceptions_or_a_comment_unless_it_asks() {
    let ban = "
[[ban]]
pattern = \"bad\"
paths = [\"src/**\", \"run.sh\"]
except = [\"src/ok.rs\"]
reason = \"why\"
[[ban]]
pattern = \"WORSE\"
paths = [\"src/**\"]
reason = \"no\"
comments = true
ignore_case = true
";
    let files = [
        ("run.sh", "// bad\n"),
        ("src/a.rs", "x\nbad\n  // bad\n// worse\n"),
        ("src/b.swift", "// bad\n"),
        ("src/ok.rs", "bad\n"),
        ("other.rs", "bad\n"),
    ];
    let got = scanned("bans", &arch(ban), &Listed::default(), &files);
    assert_eq!(
        got.bad,
        [
            "run.sh:1: `bad` is banned here: why",
            "src/a.rs:2: `bad` is banned here: why",
            "src/a.rs:4: `WORSE` is banned here: no",
        ]
    );
}

#[test]
fn a_size_over_its_limit_fails_unless_its_baseline_holds_it() {
    let size = "
[[size]]
paths = [\"src/**\", \"justfile\"]
exclude = [\"src/big.rs\"]
max_file_lines = 4
max_fn_lines = 2
[[size]]
paths = [\"src/a.rs\"]
max_file_lines = 3
";
    let long = "fn a() {\n    b();\n}\n\nfn c() {\n}\n";
    let files = [
        ("justfile", "1\n2\n3\n4\n5\n"),
        ("src/a.rs", long),
        ("src/big.rs", long),
        ("src/fits.rs", "fn a() {\n}\n3\n4\n"),
    ];
    let a = arch(size);
    let got = scanned("sizes", &a, &Listed::default(), &files);
    let over = |at: &str, key: &str, n, max, was: &str| {
        format!("{at}: `{key}` is {n} lines, over {max} (baseline {was})")
    };
    assert_eq!(
        got.bad,
        [
            over("justfile:1", "justfile", 5, 4, "None"),
            over("src/a.rs:1", "src/a.rs", 6, 4, "None"),
            over("src/a.rs:1", "src/a.rs:a", 3, 2, "None"),
            over("src/a.rs:1", "src/a.rs", 6, 3, "None"),
        ]
    );
    let keys: Vec<String> = got.sizes.keys().cloned().collect();
    assert_eq!(keys, owned(&["justfile", "src/a.rs", "src/a.rs:a"]));
    let sizes = [("justfile", 5), ("src/a.rs", 5), ("src/a.rs:a", 9)];
    let listed = Listed {
        sizes: sizes.map(|(k, n)| (k.to_owned(), n)).into(),
        ..Listed::default()
    };
    let got = scanned("held", &a, &listed, &files);
    let grown = |max| over("src/a.rs:1", "src/a.rs", 6, max, "Some(5)");
    assert_eq!(got.bad, [grown(4), grown(3)]);
}
