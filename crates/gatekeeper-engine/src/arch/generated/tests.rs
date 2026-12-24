use super::*;
use crate::arch::config::parse;
use crate::testing::Dir;
use gatekeeper_model::Config;

#[test]
fn a_shared_file_falls_under_a_size_rule() {
    let a = parse(
        "shared = [\"a.rs\", \"b/*.rs\", \"c/**\", \"d.rs\", \"e/**\"]\n[[size]]\npaths = [\"a.rs\", \"b/*.rs\", \"c/**/*.rs\"]\n",
        "at",
    );
    let why = "falls under no `[[size]]` rule: a shared file must be kept from growing";
    let want = ["d.rs", "e/**"].map(|f| format!(".drover/arch.toml: shared `{f}` {why}"));
    assert_eq!(unsized_shared(&a.expect("arch")), want);
}

fn checked(dir: &Dir, generated: &str, generate: &str) -> Vec<String> {
    let text = format!("generated = [{generated}]\ngenerate = \"{generate}\"\n");
    let a = parse(&text, "at").expect("arch");
    dir.checked(Config::default(), |cx| stale(cx, &a).expect("ran"))
}

#[test]
fn a_generated_file_is_what_its_command_writes_and_the_tree_is_left_as_it_was() {
    let dir = Dir::of(
        "arch-generated",
        &[("one", "1\n"), ("out/a", "a\n"), ("out/b", "b\n")],
    );
    let differs = |file: &str, cmd: &str| {
        format!(
            "{file}: differs from what `{cmd}` writes: run it and commit the output, never hand-merge a generated file"
        )
    };
    let fresh = "echo 1 > one; echo a > out/a; echo b > out/b";
    assert_eq!(
        checked(&dir, "\"one\", \"out/*\"", fresh),
        Vec::<String>::new()
    );
    let other = "echo 2 > one; echo a > out/a; echo c > out/c";
    let want = ["one", "out/b", "out/c"].map(|f| differs(f, other));
    assert_eq!(checked(&dir, "\"one\", \"out/*\"", other), want);
    let kept = ["one", "out/a", "out/b", "out/c"].map(|f| dir.read(f));
    assert_eq!(
        kept,
        [
            Some("1\n".into()),
            Some("a\n".into()),
            Some("b\n".into()),
            None
        ]
    );
    let broken = checked(&dir, "\"one\"", "echo no >&2; exit 3");
    assert_eq!(broken, ["`echo no >&2; exit 3` exited 3: no"]);
    let killed = checked(&dir, "\"one\"", "kill -9 $$");
    assert_eq!(killed, ["`kill -9 $$` exited -1: "]);
}

#[test]
fn with_nothing_generated_its_command_never_runs() {
    let dir = Dir::of("arch-generated-none", &[]);
    let a = parse("generate = \"touch ran\"\n", "at").expect("arch");
    assert_eq!(
        dir.checked(Config::default(), |cx| stale(cx, &a).expect("skipped")),
        Vec::<String>::new()
    );
    assert_eq!(dir.read("ran"), None);
}
