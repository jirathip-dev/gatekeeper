use super::*;
use crate::testing::Dir;

#[test]
fn a_repo_with_no_arch_file_has_no_rules_and_a_bad_one_is_an_error() {
    let dir = Dir::of("arch-config", &[]);
    assert!(load(dir.path()).expect("none").is_none());
    assert_eq!(generated(dir.path()).expect("none"), []);
    dir.write(PATH, "generated = [\"a.rs\"]\ngenerate = \"sh gen.sh\"\n");
    let a = load(dir.path()).expect("arch").expect("some");
    assert_eq!(a.generate.as_deref(), Some("sh gen.sh"));
    let listed = generated(dir.path()).expect("listed");
    assert_eq!(
        listed.iter().map(ToString::to_string).collect::<Vec<_>>(),
        ["a.rs"]
    );
    dir.write(PATH, "nonsense = 1\n");
    let err = load(dir.path()).map(|_| ()).expect_err("unknown").0;
    assert!(err.starts_with("parsing .drover/arch.toml: "), "{err}");
    std::fs::remove_file(dir.path().join(PATH)).expect("rm");
    std::fs::create_dir(dir.path().join(PATH)).expect("a folder in its place");
    assert!(load(dir.path()).is_err());
    assert!(generated(dir.path()).is_err());
}

#[test]
fn an_arch_file_is_refused_for_docs_and_for_generated_files_nothing_writes() {
    let refused = |text: &str| parse(text, "at").map(|_| ()).expect_err(text).0;
    assert!(refused("[docs]\n").starts_with("at: [docs] moved to "));
    let err = refused("generated = [\"a\"]\n");
    assert_eq!(
        err,
        "at: `generated` needs `generate`, the command that writes them"
    );
}

#[test]
fn the_rules_name_their_paths_baseline_and_collect_folders() {
    let a = parse(
        "[[ban]]\npattern = \"Ab\"\npaths = [\"a/**\"]\nreason = \"r\"\n[[size]]\npaths = [\".b/*\"]\n[[collect]]\ndir = \"c/\"\n[[collect]]\ndir = \"d\"\nglob = \"*.md\"\n",
        "at",
    );
    let mut a = a.expect("arch");
    assert_eq!(a.named(), ["a/**", ".b/*"]);
    assert_eq!(a.baseline(), ".drover/arch-baseline.txt");
    a.baseline = Some("own.txt".into());
    assert_eq!(a.baseline(), "own.txt");
    let entries: Vec<String> = a.collect.iter().map(Collect::entries).collect();
    assert_eq!(entries, ["c/*", "d/*.md"]);
    let ban = a.ban.first_mut().expect("ban");
    assert!(ban.hits("xAbx") && !ban.hits("ab"));
    ban.ignore_case = true;
    assert!(ban.hits("aB") && !ban.hits("a"));
}
