use super::*;
use crate::docs::scope::Class;
use crate::testing::Dir;
use gatekeeper_model::Config;

fn table(text: &str) -> Names {
    toml::from_str(text).expect("names")
}

fn sets(text: &str, sets: &str) -> (Vec<String>, Vec<String>) {
    let dir = Dir::of(&format!("names-{}", text.len()), &[("names.txt", text)]);
    let names = table(&format!("file = \"names.txt\"\n[sets]\n{sets}"));
    let listed = [Glob::try_from("names.txt".to_owned()).expect("glob")];
    dir.checked(Config::default(), |cx| {
        let (sets, bad) = read(cx, Some(&names), &listed).expect("read");
        let held = sets.0.into_iter();
        let held = held.map(|(s, _, names)| format!("{s}: {}", Vec::from_iter(names).join(" ")));
        (held.collect(), bad)
    })
}

#[test]
fn a_names_file_reads_into_its_sets_and_each_bad_line_is_named() {
    let (held, bad) = sets(
        "verb\tcheck\n\nverb\tlist\nother\tx\n",
        "verb = [\"run {name}\"]\n",
    );
    assert_eq!((held, bad), (vec!["verb: check list".to_owned()], vec![]));
    let (_, bad) = sets("verb\ta\nBad\tx\nverb\t\nverb\tb`\nverb\n", "verb = []\n");
    let line = |n| format!("names: line {n} is not <set> TAB <name> [TAB <description>]");
    assert_eq!(bad, [2, 3, 4, 5].map(line));
    let (held, bad) = sets("verb\ta\n", "core = []\n");
    assert_eq!(held, ["core: "]);
    assert_eq!(bad, ["names: set `core` has no name"]);
}

#[test]
fn a_described_set_describes_every_name_and_no_two_alike() {
    let (_, bad) = sets(
        "verb\ta\tone\nverb\tb\tone\nverb\tc\nverb\td\ttwo\n",
        "verb = []\n",
    );
    assert_eq!(
        bad,
        [
            "names: verb `b` has the description of `a`",
            "names: verb `c` has no description",
        ]
    );
}

#[test]
fn a_names_source_that_is_unlisted_gone_or_fails_says_so() {
    let dir = Dir::of("names-source", &[("n.txt", "a\tb\n")]);
    let at = |text: &str, listed: &[Glob]| {
        let (found, bad) = dir
            .checked(Config::default(), |cx| every(cx, &table(text), listed))
            .expect("every");
        (found.map(|f| f.len()), bad)
    };
    let unlisted = vec!["names: `n.txt` is not listed as generated".to_owned()];
    assert_eq!(at("file = \"n.txt\"", &[]), (Some(1), unlisted));
    let (found, bad) = at("file = \"gone.txt\"", &[]);
    assert_eq!((found, bad.len()), (None, 1));
    assert!(bad[0].starts_with("names: `gone.txt`: "), "{bad:?}");
    assert_eq!(at("run = \"cat n.txt\"", &[]), (Some(1), vec![]));
    let (found, bad) = at("run = \"echo a >&2; echo why >&2; exit 3\"", &[]);
    let want = "names: `echo a >&2; echo why >&2; exit 3` exited 3: why";
    assert_eq!((found, bad), (None, vec![want.to_owned()]));
    let (found, bad) = at("run = \"kill -9 $$\"", &[]);
    let want = "names: `kill -9 $$` exited -1: ";
    assert_eq!((found, bad), (None, vec![want.to_owned()]));
    let gone = table("file = \"gone.txt\"\n[sets]\nverb = []\n");
    for (names, want) in [(Some(&gone), (0, 1)), (None, (0, 0))] {
        let count = dir.checked(Config::default(), |cx| {
            let (sets, bad) = read(cx, names, &[]).expect("read");
            (sets.0.len(), bad.len())
        });
        assert_eq!(count, want);
    }
}

#[test]
fn a_span_that_claims_a_name_no_set_holds_is_unknown() {
    let names = table(
        "run = \"x\"\n[sets]\ncore = [\"core/{name}\"]\nverb = [\"gk {name}\", \"core/{name}\"]\n",
    );
    let held = |names: &[&str]| names.iter().map(|n| (*n).to_owned()).collect();
    let each = names.sets.iter().zip([held(&["arch"]), held(&["check"])]);
    let sets = Sets(each.map(|((s, p), h)| (s, p.as_slice(), h)).collect());
    let doc = Doc {
        path: "a.md".into(),
        class: Class::Current,
    };
    let spans = [
        "core/arch",
        "core/check",
        "core/gone",
        "gk gone",
        "gk",
        "core/skip",
    ];
    let text = Text {
        spans: spans.map(str::to_owned).into(),
        links: vec![],
    };
    let skip = [Glob::try_from("core/skip".to_owned()).expect("glob")];
    assert_eq!(
        unknown(&sets, &skip, &doc, &text),
        [
            "a.md: `core/gone`: no core `gone`",
            "a.md: `gk gone`: no verb `gone`"
        ]
    );
}
