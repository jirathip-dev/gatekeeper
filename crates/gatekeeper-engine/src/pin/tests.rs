use super::*;
use crate::testing::Dir;

const SHA: &str = "0123456789abcdef0123456789abcdef01234567";
const GATES: &str = "jirathip-dev/gatekeeper/.github/workflows/gates.yml";

#[test]
fn a_call_is_a_uses_line_of_a_gatekeeper_workflow_elsewhere() {
    let line = format!("    uses: {GATES}@{SHA} # v1.0.0 ");
    let head = format!("    uses: {GATES}");
    assert_eq!(call(&line), Some((head.as_str(), SHA, "v1.0.0")));
    let bare = format!("- uses: {GATES}@main");
    let head = format!("- uses: {GATES}");
    assert_eq!(call(&bare), Some((head.as_str(), "main", "")));
    for line in [
        "uses: actions/checkout@v4",
        "uses: ./x/gatekeeper/.github/workflows/gates.yml@v1",
        "uses: jirathip-dev/gatekeeper/.github/workflows/gates.yml",
        "run: x/gatekeeper/.github/workflows/gates.yml@v1",
    ] {
        assert_eq!(call(line), None, "{line}");
    }
}

#[test]
fn a_commit_is_forty_lowercase_hex_digits() {
    assert!(is_commit(SHA));
    for bad in [
        &SHA[1..],
        &SHA.replace('a', "A"),
        &SHA.replace('a', "g"),
        "",
    ] {
        assert!(!is_commit(bad), "{bad}");
    }
}

#[test]
fn a_version_is_three_numbers() {
    assert_eq!(semver("1.20.3"), Some([1, 20, 3]));
    for bad in ["1.2", "1.2.3.4", "1.2.x", "v1.2.3", "", "latest"] {
        assert_eq!(semver(bad), None, "{bad}");
    }
}

#[test]
fn a_repo_s_workflows_are_its_files_in_order() {
    let dir = Dir::of(
        "pin-workflows",
        &[
            (".github/workflows/b.yml", ""),
            (".github/workflows/a.yml", ""),
            (".github/workflows/sub/c.yml", ""),
        ],
    );
    let at = dir.path().join(".github/workflows");
    assert_eq!(
        workflow_files(dir.path()),
        [at.join("a.yml"), at.join("b.yml")]
    );
    assert_eq!(workflow_files(&at), Vec::<PathBuf>::new());
}

#[test]
fn a_signature_s_comment_names_the_repo_the_tag_and_a_commit() {
    let dir = Dir::of("pin-signed", &[]);
    let told = |comment: &str| {
        let text = format!("untrusted comment: x\nRW\n{comment}\nsig\n");
        dir.write("SHA256SUMS.minisig", &text);
        signed_commit(dir.path(), "v1.2.3").map_err(|e| e.0)
    };
    let good = format!("{REPO} v1.2.3 {SHA}");
    assert_eq!(
        told(&format!("trusted comment: {good}")),
        Ok(SHA.to_owned())
    );
    for bad in [
        format!("other/repo v1.2.3 {SHA}"),
        format!("{REPO} v1.2.4 {SHA}"),
        format!("{REPO} v1.2.3 main"),
        format!("{good} more"),
        String::new(),
    ] {
        let want = format!(
            "v1.2.3: the signature's trusted comment is `{bad}`, not `{REPO} v1.2.3 <commit>`: refused"
        );
        assert_eq!(told(&format!("trusted comment: {bad}")), Err(want));
    }
}

#[test]
fn a_file_is_written_only_when_it_changes() {
    let dir = Dir::of("pin-write", &[("a", "1")]);
    let told = |text: &str| write(dir.path(), "a", text, "new").expect("written");
    assert_eq!(told("1"), "a: unchanged");
    assert_eq!(told("2"), "a: new");
    assert_eq!(dir.read("a").as_deref(), Some("2"));
}

#[test]
fn a_pin_table_replaces_the_old_pin_and_nothing_else() {
    let sums = [("aarch64-apple-darwin".to_owned(), "ab".repeat(32))].into();
    let pinned = format!(
        "[pin]\nversion = \"1.2.3\"\naarch64-apple-darwin = \"{}\"\n",
        "ab".repeat(32)
    );
    let head = "packs = []\nintegration = \"main\"\n";
    let budgets = "[budgets]\n\"core/docs\" = 7\n";
    let want = format!("{head}{budgets}\n{pinned}");
    for old in [
        format!("{head}pin = \"checkout\"\n{budgets}"),
        format!("{head}[pin]\nversion = \"1.0.0\"\nx = \"y\"\n{budgets}"),
    ] {
        assert_eq!(pin_table(&old, "1.2.3", &sums).expect("table"), want);
    }
}

#[test]
fn a_repo_s_calls_are_moved_and_its_other_workflows_left_alone() {
    let other = "on: push\njobs:\n  a:\n    uses: actions/x@v1";
    let calls = format!("jobs:\n  a:\n    uses: {GATES}@old # v1\n  b:\n    uses: {GATES}@old\n");
    let dir = Dir::of(
        "pin-calls",
        &[
            (".github/workflows/a.yml", &calls),
            (".github/workflows/b.yml", other),
        ],
    );
    let mut said = Vec::new();
    workflows(dir.path(), SHA, "2.0.0", &mut said).expect("moved");
    let want = format!(".github/workflows/a.yml: 2 uses: lines -> @{SHA} # v2.0.0");
    assert_eq!(said, [want]);
    let new = format!("uses: {GATES}@{SHA} # v2.0.0");
    let moved = format!("jobs:\n  a:\n    {new}\n  b:\n    {new}\n");
    assert_eq!(dir.read(".github/workflows/a.yml"), Some(moved));
    assert_eq!(dir.read(".github/workflows/b.yml").as_deref(), Some(other));
}
