use crate::support::{CONFIG, gk, repo};
use std::fs;

const SHARDED: &str =
    "about = \"sharded\"\nfix = \"none\"\nbudget_secs = 5\nshards = 3\nrun = \"echo {shard}\"\n";
const DB_LEG: &str =
    "about = \"db\"\nfix = \"none\"\nbudget_secs = 5\nleg = \"db\"\nrun = \"true\"\n";
const SEED_LEG: &str =
    "about = \"seed\"\nfix = \"none\"\nbudget_secs = 5\nleg = \"seed\"\nrun = \"true\"\n";
const LEGS: &str =
    "\n[legs.db]\nplatform = \"linux\"\n\n[legs.seed]\nplatform = \"linux\"\nafter = \"db\"\n";

#[test]
fn shards_n_splits_a_gate_on_a_local_run_and_an_after_leg_runs_last() {
    let root = repo(
        "local-shards",
        &format!("{CONFIG}{LEGS}"),
        &[("unit", SHARDED), ("db", DB_LEG), ("seed", SEED_LEG)],
    );
    let (code, out) = gk(&root, &["check"], &[]);
    assert_eq!(code, 0, "{out}");
    assert!(
        out.contains("· legs db local 1/3 local 2/3 local 3/3 seed ·"),
        "{out}"
    );
    let (code, out) = gk(&root, &["check", "--leg", "local", "--shard", "2/3"], &[]);
    assert_eq!(code, 0, "{out}");
    let log = fs::read_to_string(root.join("target/gatekeeper/local-unit.log")).expect("log");
    assert!(log.contains("2/3\n"), "{log}");
    let (code, out) = gk(&root, &["check", "--leg", "local", "--shard", "2/4"], &[]);
    assert_eq!(code, 2);
    assert!(
        out.contains("--shard 2/4: leg local splits into 3 here"),
        "{out}"
    );
}

#[test]
fn a_leg_the_config_does_not_back_is_a_config_error() {
    let nowhere = repo("leg-missing", CONFIG, &[("db", DB_LEG)]);
    let (code, out) = gk(&nowhere, &["check"], &[]);
    assert_eq!(code, 2);
    assert!(
        out.contains("local/db: leg `db` has no [legs.db] in the config"),
        "{out}"
    );
    let chained = format!("{CONFIG}{LEGS}\n[legs.late]\nplatform = \"linux\"\nafter = \"seed\"\n");
    let late =
        "about = \"late\"\nfix = \"none\"\nbudget_secs = 5\nleg = \"late\"\nrun = \"true\"\n";
    let root = repo(
        "legs-chained",
        &chained,
        &[("db", DB_LEG), ("seed", SEED_LEG), ("late", late)],
    );
    let (code, out) = gk(&root, &["check"], &[]);
    assert_eq!(code, 2);
    assert!(out.contains("[legs.late] after = `seed`"), "{out}");
}
