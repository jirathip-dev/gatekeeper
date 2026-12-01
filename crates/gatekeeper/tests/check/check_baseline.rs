use crate::support::{CONFIG, gk, repo};
use std::fs;

const FLOOR: &str = "about = \"the deny floor\"\nfix = \"deny it\"\nbudget_secs = 5\n\n[[step]]\ncheck = \"deny-floor\"\n";
const DENY: &str = "[advisories]\nyanked = \"deny\"\n[bans]\nmultiple-versions = \"deny\"\nwildcards = \"allow\"\n[sources]\nunknown-registry = \"deny\"\nunknown-git = \"warn\"\n";

#[test]
fn a_baseline_passes_listed_findings_fails_new_and_stale_ones_and_only_shrinks() {
    let root = repo("baseline", CONFIG, &[("floor", FLOOR)]);
    let file = root.join(".gatekeeper/baseline/local-floor.txt");
    let deny = root.join("deny.toml");
    fs::write(&deny, DENY).expect("deny");
    let (code, out) = gk(&root, &["check"], &[]);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("bans.wildcards is \"allow\""), "{out}");

    let (code, out) = gk(&root, &["baseline", "local/floor"], &[]);
    assert_eq!(code, 0, "{out}");
    assert!(
        out.contains(".gatekeeper/baseline/local-floor.txt: 2 findings"),
        "{out}"
    );
    let (code, out) = gk(&root, &["check"], &[]);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("2 listed"), "{out}");

    let fixed = DENY.replace("wildcards = \"allow\"", "wildcards = \"deny\"");
    fs::write(&deny, format!("{fixed}[licenses]\nallow = [\"WTFPL\"]\n")).expect("deny");
    let (code, out) = gk(&root, &["check"], &[]);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("licence WTFPL is outside"), "{out}");
    fs::write(&deny, &fixed).expect("deny");
    let (code, out) = gk(&root, &["check"], &[]);
    assert_eq!(code, 1, "{out}");
    assert!(
        out.contains("stale: shrink the baseline (./.gatekeeper/run baseline local/floor): deny.toml: bans.wildcards"),
        "{out}"
    );

    fs::write(&deny, format!("{fixed}[licenses]\nallow = [\"WTFPL\"]\n")).expect("deny");
    let (code, out) = gk(&root, &["baseline", "local/floor"], &[]);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("new   deny.toml: licence WTFPL"), "{out}");
    let listed = fs::read_to_string(&file).expect("baseline");
    assert_eq!(listed.lines().count(), 1, "{listed}");
    assert!(listed.contains("sources.unknown-git"), "{listed}");

    fs::write(
        &deny,
        fixed.replace("unknown-git = \"warn\"", "unknown-git = \"deny\""),
    )
    .expect("deny");
    let (code, out) = gk(&root, &["baseline", "local/floor"], &[]);
    assert_eq!(code, 0, "{out}");
    assert!(!file.exists());
    assert_eq!(gk(&root, &["check"], &[]).0, 0);
    assert_eq!(gk(&root, &["baseline", "local/nope"], &[]).0, 2);
}
