use super::*;
use crate::testing::{Dir, gate as gate_of};
use gatekeeper_model::{Decision, Gate};

const DAY: u64 = 86_400;

fn results(dir: &Dir, now: u64) -> Results {
    Results {
        store: dir.path().join("target/store"),
        read: vec![Tier::Host],
        write: Some(Tier::Host),
        config: toml::from_str("recheck = 4294967295\n").expect("config"),
        now,
        salt: "salt".to_owned(),
        ident: Ident {
            engine: "e".to_owned(),
            platform: "p".to_owned(),
            probes: std::cell::RefCell::default(),
        },
        inputs: inputs::read(dir.path(), &*dir.repo).expect("inputs"),
    }
}

fn planned(gate: Gate, projects: &[&str]) -> Planned {
    Planned {
        gate,
        decision: Decision::Run,
        projects: projects.iter().map(|p| (*p).to_owned()).collect(),
    }
}

const GATE: &str = "run = \"x\"\nversions = [\"echo 1\"]\n";

struct Told {
    ran: Option<Vec<String>>,
    note: Option<CacheNote>,
    outcome: Outcome,
}

fn told(res: &Results, planned: &Planned, dir: &Dir, took: u64, fails: bool) -> Told {
    let ws = Workspace::default();
    let mut ran = None;
    let run = |projects: &[String]| {
        ran = Some(projects.to_vec());
        let outcome = if fails {
            Outcome::Failed(Failure::Exit(1))
        } else {
            Outcome::Passed { slow: false }
        };
        let mut report = GateReport::unrun(&planned.gate, outcome);
        report.took = Millis(took);
        Ok(report)
    };
    let report = gate(
        res,
        planned,
        (Shard::ONE, &ws, None),
        (dir.path(), &*dir.programs),
        run,
    )
    .expect("gate");
    Told {
        ran,
        note: report.cache,
        outcome: report.outcome,
    }
}

fn records(dir: &Dir) -> usize {
    std::fs::read_dir(dir.path().join("target/store/host")).map_or(0, Iterator::count)
}

fn repo(name: &str) -> Dir {
    let dir = Dir::of(
        name,
        &[(".gitignore", "target\n"), ("a/x", "1"), ("b/x", "2")],
    );
    dir.commit("one");
    dir
}

#[test]
fn a_pass_of_two_projects_is_two_records_that_share_its_time() {
    let dir = repo("cache-share");
    let gate = gate_of("local/g", &format!("{GATE}projects = [\"*\"]\n"));
    let planned = planned(gate, &["a", "b"]);
    let first = told(&results(&dir, 1), &planned, &dir, 9, false);
    assert_eq!(first.ran, Some(vec!["a".to_owned(), "b".to_owned()]));
    let ran = |n: &str| (n.to_owned(), ProjectCache::Ran);
    let notes = [ran("a"), ran("b")].into();
    assert_eq!(first.note, Some(CacheNote::Projects(notes)));
    assert_eq!(records(&dir), 2);
    let again = told(&results(&dir, 2), &planned, &dir, 9, false);
    assert_eq!(again.ran, None);
    let Outcome::Cached(hit) = again.outcome else {
        panic!("{:?}", again.outcome)
    };
    assert_eq!((hit.took, hit.proof.at), (Millis(8), 1));
    assert!(matches!(again.note, Some(CacheNote::Projects(n)) if n.len() == 2));
}

#[test]
fn a_whole_gate_notes_only_what_the_cache_refused() {
    let dir = repo("cache-whole");
    let planned = planned(gate_of("local/g", GATE), &[]);
    let first = told(&results(&dir, 1), &planned, &dir, 9, false);
    assert_eq!(
        (first.ran, first.note, records(&dir)),
        (Some(vec![]), None, 1)
    );
    let hit = told(&results(&dir, 1 + 14 * DAY), &planned, &dir, 9, false);
    assert_eq!((hit.ran, hit.note), (None, None));
}

#[test]
fn an_expired_record_is_dropped_and_one_refused_for_its_parts_is_kept() {
    let dir = repo("cache-expired");
    let planned = planned(gate_of("local/g", GATE), &[]);
    told(&results(&dir, 1), &planned, &dir, 9, false);
    let late = told(&results(&dir, 2 + 14 * DAY), &planned, &dir, 9, true);
    assert_eq!(late.note, Some(CacheNote::Refused(Refusal::Expired)));
    assert_eq!(records(&dir), 0);
    told(&results(&dir, 1), &planned, &dir, 9, false);
    let store = dir.path().join("target/store/host");
    for entry in std::fs::read_dir(store).expect("store") {
        let path = entry.expect("entry").path();
        let text = std::fs::read_to_string(&path).expect("record");
        let forged = text.replace("\"engine\": \"e\"", "\"engine\": \"f\"");
        assert_ne!(forged, text);
        std::fs::write(path, forged).expect("forged");
    }
    let forged = told(&results(&dir, 2), &planned, &dir, 9, true);
    assert_eq!(forged.note, Some(CacheNote::Refused(Refusal::PartsDiffer)));
    assert_eq!(records(&dir), 1);
}
