use crate::support::{CONFIG, OK, gk, repo, three};

#[test]
fn a_skip_prints_its_reason_and_only_check_ci_runs_what_a_lane_skips() {
    let root = three("check-skip");
    let env = [("GITHUB_ACTIONS", "true"), ("CI", "true")];
    let (_, lane) = gk(&root, &["check"], &env);
    assert!(lane.contains(" · host lane · "), "{lane}");
    let skip = lane
        .lines()
        .find(|l| l.starts_with("skip  local/b-db"))
        .expect("skip line");
    assert!(
        skip.ends_with("CI only on a lane's host: needs containers"),
        "{skip}"
    );
    let (_, ci) = gk(&root, &["check", "--ci"], &[]);
    assert!(ci.contains(" · host ci"), "{ci}");
    assert!(ci.contains("ok    local/b-db"), "{ci}");
}

#[test]
fn the_ci_verb_is_unknown_and_pr_or_push_need_ci() {
    let root = three("check-ci-usage");
    let (code, out) = gk(&root, &["ci", "plan"], &[]);
    assert_eq!(code, 2, "{out}");
    assert!(out.starts_with("gatekeeper: usage: gatekeeper <"), "{out}");
    assert!(!out.contains("|ci|"), "{out}");
    for args in [&["check", "--pr", "7"][..], &["check", "--push", "staging"]] {
        let (code, out) = gk(&root, args, &[]);
        assert_eq!(code, 2, "{args:?}: {out}");
        assert!(out.contains("--pr and --push need --ci"), "{args:?}: {out}");
    }
    let both = ["check", "--ci", "--pr", "7", "--push", "staging"];
    let (code, out) = gk(&root, &both, &[]);
    assert_eq!(code, 2, "{out}");
    assert!(out.contains("give --pr or --push, not both"), "{out}");
}

#[test]
fn shards_is_one_count_and_the_old_table_is_a_retired_key() {
    let gate = |shards: &str| OK.replace("run = ", &format!("shards = {shards}\nrun = "));
    let root = repo("shards-count", CONFIG, &[("unit", &gate("2"))]);
    let (code, out) = gk(&root, &["check"], &[]);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("· legs local 1/2 local 2/2 ·"), "{out}");
    let old = gate("{ hosted = 2, self-hosted = 1 }");
    let root = repo("shards-table", CONFIG, &[("unit", &old)]);
    let (code, out) = gk(&root, &["list"], &[]);
    assert_eq!(code, 2, "{out}");
    assert!(
        out.contains("retired key") && out.contains("`shards = N`"),
        "{out}"
    );
}
