use crate::common;
use crate::support::{CONFIG, OK, Root, git, gk, real_gk, repo, report, write};
use std::fs;

const LAW: &str =
    "about = \"L1: a law\"\nfix = \"keep it\"\nbudget_secs = 5\nrun = \"true\"\n\n[law]\n";

#[test]
fn list_marks_a_law_gate_law() {
    let root = repo(
        "law-list",
        CONFIG,
        &[("law-a", &format!("{LAW}holds = [\"proofs/*.rs\"]\n"))],
    );
    fs::create_dir_all(root.join("proofs")).expect("proofs");
    fs::write(root.join("proofs/a.rs"), "").expect("proof");
    let (code, out) = gk(&root, &["list"], &[]);
    assert_eq!(code, 0, "{out}");
    let line = out
        .lines()
        .find(|l| l.starts_with("local/law-a"))
        .expect("law row");
    assert!(line.ends_with("L1: a law  law"), "{line}");
    let (code, json) = gk(&root, &["list", "--json"], &[]);
    assert_eq!(code, 0, "{json}");
    assert!(json.contains("\"proofs/*.rs\""), "{json}");
}

#[test]
fn a_law_with_empty_holds_or_an_entry_matching_no_file_is_a_config_error() {
    for (name, holds, says) in [
        ("law-empty", "holds = []", "[law] needs `holds`"),
        (
            "law-no-match",
            "holds = [\"proofs/gone.rs\"]",
            "[law] holds `proofs/gone.rs`, which matches no file",
        ),
    ] {
        let root = repo(name, CONFIG, &[("law-a", &format!("{LAW}{holds}\n"))]);
        let (code, out) = gk(&root, &["list"], &[]);
        assert_eq!(code, 2, "{name}: {out}");
        assert!(out.contains(says), "{name}: {out}");
    }
}

fn init(root: &Root) {
    fs::write(root.join(".gitignore"), "target/\ncache/\n").expect("ignore");
    fs::write(root.join("proof.rs"), "").expect("proof");
    git(root, &["init", "-q"]);
    git(root, &["add", "-A"]);
    git(root, &["commit", "-q", "-m", "fixture"]);
}

#[test]
fn law_evidence_uses_a_clean_checkout_and_the_actual_gate_outcome() {
    let config = format!("{CONFIG}\n[off]\n\"local/off\" = \"retired\"\n");
    let law = format!("{LAW}holds = [\"proof.rs\"]\n");
    let skip = format!("paths = [\"proof.rs\"]\n{law}");
    let root = repo(
        "law-report",
        &config,
        &[("a", &law), ("off", &law), ("skip", &skip), ("unit", OK)],
    );
    init(&root);
    let head = git(&root, &["rev-parse", "HEAD"]);
    let run = || {
        let (code, out) = gk(
            &root,
            &["check", "--base", "HEAD"],
            &[("GATEKEEPER_HEAD", "fake")],
        );
        assert_eq!(code, 0, "{out}");
        report(&root)
    };
    let json = run();
    assert_eq!(json["proofs"]["schema"], 1);
    assert_eq!(json["proofs"]["head"], head);
    let gates = &json["jobs"][0]["gates"];
    assert_eq!(gates[0]["proof"]["status"], "passed");
    assert_eq!(gates[0]["proof"]["law"], true);
    assert_eq!(gates[0]["proof"]["kani"], false);
    assert_eq!(gates[1]["proof"]["status"], "disabled");
    assert_eq!(gates[2]["proof"]["status"], "skipped");
    assert!(gates[3].get("proof").is_none());
    let mut old = json;
    old.as_object_mut().expect("object").remove("proofs");
    for row in old["jobs"][0]["gates"].as_array_mut().expect("rows") {
        row.as_object_mut().expect("row").remove("proof");
    }
    let legacy: gatekeeper_model::Report = serde_json::from_value(old).expect("old report");
    assert!(legacy.proofs.is_none());
    assert!(legacy.jobs[0].gates.iter().all(|g| g.proof.is_none()));
    fs::write(root.join("other"), "dirty").expect("dirty");
    assert!(run()["proofs"]["head"].is_null());
    git(&root, &["add", "other"]);
    assert!(run()["proofs"]["head"].is_null());
}

#[test]
fn a_gate_that_changes_the_checkout_cannot_claim_its_start_commit() {
    let law = format!(
        "{}holds = [\"proof.rs\"]\n",
        LAW.replace("true", "echo changed >> proof.rs")
    );
    let root = repo("law-report-moved", CONFIG, &[("a", &law)]);
    init(&root);
    let (code, out) = gk(&root, &["check"], &[]);
    assert_eq!(code, 0, "{out}");
    let json = report(&root);
    assert_eq!(json["proofs"]["schema"], 1);
    assert!(json["proofs"]["head"].is_null());
}

#[test]
fn a_clean_commit_switch_during_a_run_cannot_bind_evidence() {
    let change = "git -c user.name=t -c user.email=t@localhost -c commit.gpgsign=false commit -qm next --allow-empty";
    let law = format!("{}holds = [\"proof.rs\"]\n", LAW.replace("true", change));
    let root = repo("law-head-switch", CONFIG, &[("a", &law)]);
    let git = |args: &[&str]| common::git(&root, args);
    write(&root, ".gitignore", "target/\ncache/\n");
    write(&root, "proof.rs", "");
    for args in [
        &["init", "-q"][..],
        &["add", "-A"],
        &["commit", "-qm", "fixture"],
    ] {
        git(args);
    }
    let before = git(&["rev-parse", "HEAD"]);
    let (code, out) = real_gk(&root, &["check"], &[]);
    assert_eq!(code, 0, "{out}");
    assert_ne!(git(&["rev-parse", "HEAD"]), before);
    assert_eq!(git(&["status", "--porcelain"]), "");
    assert!(report(&root)["proofs"]["head"].is_null());
}

const RATCHET: &str =
    "about = \"ratchet\"\nfix = \"fix it\"\nbudget_secs = 5\n\n[[step]]\ncheck = \"ratchet\"\n";

fn behind_a_new_law(name: &str, edits: &str) -> Root {
    let root = repo(name, CONFIG, &[("ratchet", RATCHET)]);
    write(&root, ".gitignore", "target/\ncache/\n");
    write(&root, "proof.rs", "");
    git(&root, &["init", "-q", "-b", "feature"]);
    git(&root, &["add", "-A"]);
    git(&root, &["commit", "-q", "-m", "fork"]);
    let fork = git(&root, &["rev-parse", "HEAD"]);
    let law = ".gatekeeper/gates/law-new.toml";
    write(&root, law, &format!("{LAW}holds = [\"proof.rs\"]\n"));
    git(&root, &["add", "-A"]);
    git(&root, &["commit", "-q", "-m", "a new law on the base"]);
    let tip = git(&root, &["rev-parse", "HEAD"]);
    git(&root, &["update-ref", "refs/remotes/origin/staging", &tip]);
    git(&root, &["update-ref", "refs/heads/feature", &fork]);
    fs::remove_file(root.join(law)).expect("not on the branch");
    write(&root, edits, "edited\n");
    git(&root, &["add", "-A"]);
    git(&root, &["commit", "-q", "-m", "edit"]);
    root
}

#[test]
fn a_law_new_on_the_base_holds_its_files_with_and_without_a_named_base() {
    let args = ["check", "--gate", "local/ratchet"];
    let named = [&args[..], &["--base", "origin/staging"]].concat();
    let held = behind_a_new_law("law-new-on-base", "proof.rs");
    let free = behind_a_new_law("law-new-on-base-free", "other.rs");
    for args in [&args[..], &named] {
        let (code, out) = gk(&held, args, &[]);
        assert_eq!(code, 1, "{args:?}: {out}");
        assert!(
            out.contains("proof.rs: held by law local/law-new"),
            "{args:?}: {out}"
        );
        let (code, out) = gk(&free, args, &[]);
        assert_eq!(code, 0, "{args:?}: {out}");
    }
}

#[test]
fn a_named_base_is_judged_alike_by_its_branch_and_by_its_sha() {
    let root = behind_a_new_law("law-named-base", "proof.rs");
    let left = |revs: &[&str]| root.repo.merge_base(revs).expect("a merge base");
    let fork = left(&["origin/staging", "HEAD"]);
    let tip = left(&["origin/staging", "origin/staging"]);
    git(&root, &["update-ref", "refs/heads/release", &fork]);
    let judged = |base: &str| {
        let args = ["check", "--gate", "local/ratchet", "--base", base];
        let (code, out) = gk(&root, &args, &[]);
        let held = out.contains("proof.rs: held by law local/law-new");
        assert_eq!(code == 1, held, "{base}: {out}");
        code
    };
    assert_eq!([judged("release"), judged(&fork)], [0, 0]);
    assert_eq!([judged("origin/staging"), judged(&tip)], [1, 1]);
}
