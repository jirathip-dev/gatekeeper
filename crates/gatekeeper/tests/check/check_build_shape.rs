use crate::support::{CONFIG, gk, repo};
use std::fs;

const BUILD_SHAPE: &str = "about = \"build shape\"\nfix = \"none\"\nbudget_secs = 5\n\n[[step]]\ncheck = \"build-shape\"\n";

#[test]
fn build_shape_baseline_writes_a_crate_ceiling_lowers_it_and_never_raises_it() {
    let root = repo("build-shape", CONFIG, &[("build-shape", BUILD_SHAPE)]);
    fs::write(root.join("Cargo.toml"), "[package]\nname = \"a\"\n").expect("manifest");
    fs::create_dir_all(root.join("tests")).expect("tests");
    let test = |name: &str| root.join("tests").join(format!("{name}.rs"));
    for name in ["x", "y", "z"] {
        fs::write(test(name), "").expect("test file");
    }
    let (code, out) = gk(&root, &["check"], &[]);
    assert_eq!(code, 1, "{out}");
    assert!(
        out.contains("build-shape-a: 3 integration-test binaries, over 1"),
        "{out}"
    );

    let today = [("GATEKEEPER_TODAY", "2026-12-09")];
    let ceiling =
        |file: &str| fs::read_to_string(root.join("ci/ratchet/build-shape-a.d").join(file));
    let (code, out) = gk(&root, &["baseline", "local/build-shape"], &today);
    assert_eq!(code, 0, "{out}");
    assert_eq!(
        ceiling("2026-12-09-3.toml").expect("first"),
        "ceiling = 3\n"
    );
    let (code, out) = gk(&root, &["check"], &[]);
    assert_eq!(code, 0, "{out}");

    fs::remove_file(test("z")).expect("fold one");
    let (code, out) = gk(&root, &["check"], &[]);
    assert_eq!(code, 1, "{out}");
    assert!(
        out.contains("build-shape-a: 2 integration-test binaries, a step under the ceiling 3: ./.gatekeeper/run baseline rust/build-shape"),
        "{out}"
    );
    let (code, out) = gk(&root, &["baseline", "local/build-shape"], &today);
    assert_eq!(code, 0, "{out}");
    assert_eq!(
        ceiling("2026-12-09-2.toml").expect("lowered"),
        "ceiling = 2\n"
    );
    let (code, out) = gk(&root, &["check"], &[]);
    assert_eq!(code, 0, "{out}");

    fs::write(test("z"), "").expect("one more");
    let (code, out) = gk(&root, &["baseline", "local/build-shape"], &today);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("nothing written"), "{out}");
    let (code, out) = gk(&root, &["check"], &[]);
    assert_eq!(code, 1, "{out}");
    assert!(
        out.contains("build-shape-a: 3 integration-test binaries, over the ceiling 2"),
        "{out}"
    );
}
