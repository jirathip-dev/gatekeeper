use super::*;
use crate::testing::{Dir, gate};
use gatekeeper_model::{Failure, Hit, Millis, Proof, Skip, Tier};

const START: &str = "Kani Rust Verifier 0.68.0 (cargo plugin)\n";
const RUN: &str = "Checking harness proofs::alpha...\nVERIFICATION:- SUCCESSFUL\n";
const END: &str = "Complete - 1 successfully verified harnesses, 0 failures, 1 total.\n";

fn collect(text: &str) -> (ProofStatus, Vec<String>) {
    let mut names = BTreeSet::new();
    let status = parse(text.as_bytes(), &mut names);
    (status, names.into_iter().collect())
}

#[test]
fn a_fifo_at_the_log_path_is_incomplete_and_never_opened() {
    let path = std::env::temp_dir().join(format!("gatekeeper-fifo-{}", std::process::id()));
    crate::fs::remove_file(&path).expect("clean");
    runner::ok("mkfifo", &[&path.to_string_lossy()], Path::new(".")).expect("fifo");
    let (done, status) = std::sync::mpsc::channel();
    let log = path.clone();
    std::thread::spawn(move || done.send(read(&log, &mut BTreeSet::new())));
    let status = status.recv_timeout(std::time::Duration::from_secs(10));
    crate::fs::remove_file(&path).expect("clean");
    assert_eq!(status, Ok(ProofStatus::Incomplete));
}

#[test]
fn only_complete_distinct_harnesses_count() {
    let first = format!("{START}{RUN}{END}");
    let other = RUN.replace("alpha", "beta");
    let two = END.replace('1', "2");
    for text in [
        format!("$ cargo kani\n{START}{other}{RUN}{two}"),
        format!("{first}{START}{other}{END}"),
    ] {
        assert_eq!(
            collect(&text),
            (
                ProofStatus::Verified,
                vec!["proofs::alpha".into(), "proofs::beta".into()]
            )
        );
    }
    for text in [
        format!("{START}{RUN}"),
        format!("{START}{RUN}{START}{END}"),
        format!("{START}Checking harness x...\n{RUN}{END}"),
        format!("{START}{RUN}{two}"),
        format!("{START}{RUN}{RUN}{two}"),
        format!("{START}Checking harness x...\n{END}"),
        END.replace('1', "0"),
        format!("{first}{START}{other}"),
        format!("{first}Failed to match the following harness(es):"),
        first.replace("SUCCESSFUL", "FAILED"),
        first.replace("0 failures", "1 failures"),
        first.replace("proofs::alpha", "invalid name: do not copy"),
    ] {
        assert_eq!(collect(&text).0, ProofStatus::Incomplete, "{text}");
    }
}

#[test]
fn empty_selection_and_non_identifiers_never_identify_a_proof() {
    let zero = END.replace('1', "0");
    for text in [
        String::new(),
        format!("{START}{zero}"),
        "$ cargo kani --harness missing".into(),
    ] {
        assert_eq!(collect(&text), (ProofStatus::Empty, vec![]));
    }
    for bad in [
        "",
        "path/tool",
        "a:b",
        "a::",
        "::a",
        "x --arg=value",
        "99",
        "a\nb",
        &"a".repeat(513),
    ] {
        assert!(!identifier(bad));
    }
}

const LAW: &str = "run = \"x\"\n[law]\nholds = [\"a\"]\n";
const KANI: &str = "run = \"cargo kani\"\n";

#[test]
fn a_gate_that_calls_kani_is_known_by_its_steps() {
    let step = |s: &str| kani(&gate("local/g", s));
    let run = |line: &str| step(&format!("run = \"{line}\"\n"));
    assert!(step("[[step]]\ntool = \"kani\"\n"));
    assert!(!step("[[step]]\ntool = \"farrier\"\n"));
    assert!(!step("[[step]]\ncheck = \"docs\"\n"));
    for line in [
        "{tool:kani} x",
        "~/bin/cargo-kani x",
        "cargo-kani",
        "x && cargo kani --tests",
        "~/.cargo/bin/cargo kani",
    ] {
        assert!(run(line), "{line}");
    }
    for line in [
        "{tool:farrier} kani",
        "cargo test kani",
        "echo kani",
        "cargo",
        "my-cargo kani",
        "kani cargo",
    ] {
        assert!(!run(line), "{line}");
    }
}

#[test]
fn a_head_is_told_only_for_the_whole_of_a_clean_tree() {
    let dir = Dir::of("evidence-head", &[("a", "1"), ("in/b", "2")]);
    assert_eq!(clean_head(dir.path()), None);
    let head = dir.commit("one");
    assert_eq!(clean_head(dir.path()), Some(head.clone()));
    assert_eq!(clean_head(&dir.path().join("in")), None);
    let source = |head: &str| ProofSource {
        schema: 1,
        head: Some(head.to_owned()),
    };
    let ends = |mut s: ProofSource| {
        finish(Some(&mut s), dir.path());
        s.head
    };
    assert_eq!(ends(source(&head)), Some(head.clone()));
    assert_eq!(ends(source(&head.replace(|c: char| c != '0', "0"))), None);
    dir.write("new", "");
    assert_eq!(clean_head(dir.path()), None);
    assert_eq!(ends(source(&head)), None);
}

#[test]
fn a_run_s_proof_says_what_became_of_its_gate() {
    let log = [START, RUN, END].concat();
    let dir = Dir::of("evidence-run", &[("log", &log), ("bad", START)]);
    let proof = Proof {
        tier: Tier::Host,
        at: 1,
        commit: None,
    };
    let hit = || Hit {
        proof: proof.clone(),
        took: Millis(1),
    };
    let told = |toml: &str, outcome: Outcome, log: &str, cache: Option<ProjectCache>| {
        let gate = gate("local/g", toml);
        let mut done = GateReport::unrun(&gate, outcome);
        done.log = log.to_owned();
        done.cache = cache.map(|c| CacheNote::Projects([("a".to_owned(), c)].into()));
        let p = observe(&gate, &done, dir.path())?;
        Some((p.law, p.kani, p.status, p.harnesses.len()))
    };
    let passed = || Outcome::Passed { slow: false };
    let failed = || Outcome::Failed(Failure::Exit(1));
    let law = |s| Some((true, false, s, 0));
    assert_eq!(told("run = \"x\"\n", passed(), "log", None), None);
    for (outcome, want) in [
        (passed(), ProofStatus::Passed),
        (failed(), ProofStatus::Failed),
        (Outcome::Off("why".to_owned()), ProofStatus::Disabled),
        (Outcome::Skipped(Skip::Nightly), ProofStatus::Skipped),
        (Outcome::Cached(hit()), ProofStatus::Cached),
    ] {
        assert_eq!(told(LAW, outcome, "log", None), law(want), "{want:?}");
    }
    let kani = |s, n| Some((false, true, s, n));
    let ran = |log: &str, cache| told(KANI, passed(), log, cache);
    assert_eq!(ran("log", None), kani(ProofStatus::Verified, 1));
    assert_eq!(ran("bad", None), kani(ProofStatus::Empty, 0));
    assert_eq!(ran("none", None), kani(ProofStatus::Incomplete, 0));
    std::os::unix::fs::symlink("log", dir.path().join("link")).expect("link");
    assert_eq!(ran("link", None), kani(ProofStatus::Incomplete, 0));
    assert_eq!(
        told(KANI, failed(), "log", None),
        kani(ProofStatus::Failed, 1)
    );
    let whole = ran("log", Some(ProjectCache::Ran));
    assert_eq!(whole, kani(ProofStatus::Verified, 1));
    let part = ran("log", Some(ProjectCache::Cached(hit())));
    assert_eq!(part, kani(ProofStatus::Incomplete, 1));
}

#[test]
fn a_nightly_gate_s_proof_says_so() {
    let dir = Dir::of("evidence-nightly", &[]);
    for (when, want) in [("nightly", true), ("always", false)] {
        let gate = gate("local/g", &format!("when = \"{when}\"\n{LAW}"));
        let done = GateReport::unrun(&gate, Outcome::Passed { slow: false });
        let proof = observe(&gate, &done, dir.path()).expect("proof");
        assert_eq!(proof.nightly, want, "{when}");
    }
}
