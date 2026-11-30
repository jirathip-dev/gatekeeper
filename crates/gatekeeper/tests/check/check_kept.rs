use crate::support::{CONFIG, gk, repo};

const SHOTS: &str = "about = \"ui\"\nfix = \"none\"\nbudget_secs = 5\nrun = \"mkdir -p shots && echo a > shots/a.png; exit 1\"\n\n[[upload]]\nname = \"ui-390\"\npaths = [\"shots/*.png\"]\n\n[[upload]]\nname = \"db\"\npaths = [\"db/*.dump\"]\n";

#[test]
fn a_lane_sees_where_a_failed_gates_kept_files_are_and_what_matched_nothing() {
    let root = repo("kept-lane", CONFIG, &[("ui", SHOTS)]);
    let (code, out) = gk(&root, &["check"], &[]);
    assert_eq!(code, 1, "{out}");
    assert!(
        out.contains("      files: ui-390 (1) target/gatekeeper/files/ui-390/\n"),
        "{out}"
    );
    assert!(
        out.contains("      files: db (0) nothing matched db/*.dump\n"),
        "{out}"
    );
    assert!(
        root.join("target/gatekeeper/files/ui-390/shots/a.png")
            .is_file()
    );
}
