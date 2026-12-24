use super::*;
use crate::testing::Dir;

#[test]
fn a_walk_finds_every_manifest_but_in_hidden_and_built_folders() {
    let dir = Dir::of(
        "graph-walk",
        &[
            ("m", ""),
            ("a/m", ""),
            ("a/b/m", ""),
            ("a/plain", ""),
            ("c/deep/er/m", ""),
            (".old/m", ""),
            ("a/.old/m", ""),
            ("a/node_modules/x/m", ""),
            ("target/x/m", ""),
        ],
    );
    let walked = |rel: &str| {
        let glob = Glob::try_from(rel.to_owned()).expect("glob");
        let at = (dir.path(), "m");
        projects(at, (&[glob], &[], false), |dir, _| Ok(dir.to_owned())).expect("walk")
    };
    assert_eq!(walked("**"), ["a", "a/b", "c/deep/er"]);
    assert_eq!(walked("a/**"), ["a/b"]);
    assert_eq!(walked("none/**"), Vec::<String>::new());
}

#[test]
fn packages_are_named_by_their_manifests_or_the_whole_workspace_is() {
    let dir = Dir::of(
        "graph-args",
        &[
            ("a/Cargo.toml", "[package]\nname = \"one\"\n"),
            ("b/Cargo.toml", "[package]\nname = \"two\"\n"),
            ("virtual/Cargo.toml", "[workspace]\nmembers = []\n"),
            ("web/package.json", "{}"),
        ],
    );
    let args = |roots: &[&str]| {
        let roots: Vec<String> = roots.iter().map(|r| (*r).to_owned()).collect();
        cargo::package_args(dir.path(), &roots)
            .expect("args")
            .join(" ")
    };
    assert_eq!(args(&["a", "web", "virtual", "b"]), "-p one -p two");
    assert_eq!(args(&["web", "virtual"]), "--workspace");
    assert_eq!(args(&[]), "--workspace");
}

#[test]
fn a_pnpm_workspace_s_packages_are_read_past_blanks_and_comments() {
    let yaml = "# top\ncatalog:\n  - no\npackages:\n\n# web\n  - \"apps/*\"\n  # all\n\n  - './libs/*'\n- '!libs/old'\nother:\n  - no\n";
    let dir = Dir::of(
        "graph-pnpm",
        &[
            ("pnpm-workspace.yaml", yaml),
            (
                "apps/web/package.json",
                "{\"name\": \"web\", \"dependencies\": {\"ui\": \"*\", \"x\": \"1\"}}",
            ),
            ("libs/ui/package.json", "{\"name\": \"ui\"}"),
            ("libs/old/package.json", "{}"),
            ("no/package.json", "{}"),
        ],
    );
    let graph = read(dir.path(), &[GraphKind::Pnpm].into()).expect("graph");
    let needs = |n: &str| graph.projects.get(n).cloned();
    assert_eq!(graph.projects.len(), 2, "{:?}", graph.projects);
    assert_eq!(needs("apps/web"), Some(["libs/ui".to_owned()].into()));
    assert_eq!(needs("libs/ui"), Some(BTreeSet::new()));
}
