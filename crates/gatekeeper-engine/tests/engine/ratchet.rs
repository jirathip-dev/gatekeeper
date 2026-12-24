use gatekeeper_engine::ratchet::pubs::{self, Member};
use gatekeeper_engine::ratchet::{judge, reports, trailer};
use gatekeeper_engine::{config, packs};
use gatekeeper_model::{CountName, Counted, Gate, Glob};
use serde::Deserialize;
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use crate::rng;

#[derive(Deserialize)]
struct Dir {
    dir: String,
    published: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Case {
    #[serde(rename = "about")]
    _about: String,
    machete: Option<String>,
    jscpd: Option<String>,
    clippy: Option<String>,
    oxlint: Option<String>,
    #[serde(default)]
    members: Vec<Dir>,
    #[serde(default)]
    exported: Vec<Glob>,
    files: Option<BTreeMap<String, String>>,
    word: Option<String>,
    bodies: Option<String>,
    before: Option<String>,
    after: Option<String>,
    out: Vec<String>,
}

fn run(case: Case) -> Vec<String> {
    if let (Some(before), Some(after)) = (case.before, case.after) {
        return judge::added(&before, &after);
    }
    if let Some(stdout) = case.machete {
        return reports::machete(&stdout);
    }
    if let Some(report) = case.jscpd {
        let found = reports::jscpd(&report).expect("a jscpd report");
        let total = format!("{} duplicated lines", found.duplicated_lines);
        let each = found.by_format.iter().map(|(f, n)| format!("{f} {n}"));
        return std::iter::once(total)
            .chain(each)
            .chain(found.clones)
            .collect();
    }
    if let Some(json_lines) = case.clippy {
        return reports::clippy(&json_lines);
    }
    if let Some(json) = case.oxlint {
        return reports::oxlint(&serde_json::from_str(&json).expect("oxlint json"));
    }
    if let (Some(word), Some(bodies)) = (case.word, case.bodies) {
        let found = trailer::find(&bodies, &word);
        let line = |t: &trailer::Trailer| {
            let record = t
                .record
                .as_ref()
                .map_or_else(String::new, |r| format!("{r} "));
            format!("{record}{} → {} (#{}, q{})", t.old, t.new, t.issue, t.ask)
        };
        return found.iter().map(line).collect();
    }
    let members: Vec<Member> = (case.members.into_iter())
        .map(|d| Member {
            dir: d.dir,
            published: d.published,
        })
        .collect();
    let files: Vec<(String, String)> = case.files.expect("files").into_iter().collect();
    pubs::scan(&members, &files, &case.exported)
}

#[test]
fn each_ratchet_case_reads_its_input_into_exactly_its_lines() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/ratchet");
    let mut seen = 0;
    for entry in fs::read_dir(&dir).expect("tests/ratchet") {
        let path = entry.expect("entry").path();
        let name = path
            .file_name()
            .expect("name")
            .to_string_lossy()
            .into_owned();
        let text = fs::read_to_string(path.join("case.toml")).expect("case.toml");
        let case: Case = toml::from_str(&text).unwrap_or_else(|e| panic!("{name}: {e}"));
        let want = case.out.clone();
        assert_eq!(run(case), want, "{name}");
        seen += 1;
    }
    assert_eq!(seen, 14);
}

#[test]
fn bug_186_for_any_list_an_entry_that_only_moved_is_never_new() {
    let mut next = rng::rng();
    for _ in 0..500 {
        let (mut before, mut after, mut new) = (Vec::new(), Vec::new(), Vec::new());
        for i in 0..next(12) {
            let line = format!("src/a{}.rs: fn f{i}: over 60 lines", next(3));
            let moved = format!("src/moved{}.rs: fn f{i}: over 60 lines", next(3));
            match next(4) {
                0 => {
                    new.push(line.clone());
                    after.push(line);
                }
                1 => before.push(line),
                2 => {
                    before.push(line.clone());
                    after.push(line);
                }
                _ => {
                    before.push(line);
                    after.push(moved);
                }
            }
        }
        before.reverse();
        let (before, after) = (before.join("\n"), after.join("\n"));
        assert_eq!(judge::added(&before, &after), new, "{before}\n->\n{after}");
    }
}

#[test]
fn a_ceiling_is_met_from_its_top_down_to_one_line_over_a_whole_step_under_it() {
    let at = |n: u32, lowest: Option<u32>| {
        let c = Counted {
            name: CountName::duplication(),
            n,
            step: 5,
            unit: "lines",
            gate: "core/duplication",
        };
        judge::ceiling(&c, lowest)
    };
    let lower = "./.gatekeeper/run baseline core/duplication";
    assert_eq!(at(3, None), [format!("duplication: no ceiling: {lower}")]);
    assert_eq!(
        at(11, Some(10)),
        ["duplication: 11 lines, over the ceiling 10"]
    );
    assert_eq!(at(10, Some(10)), Vec::<String>::new());
    assert_eq!(at(6, Some(10)), Vec::<String>::new());
    assert_eq!(
        at(5, Some(10)),
        [format!(
            "duplication: 5 lines, a step under the ceiling 10: {lower}"
        )]
    );
    for (n, step, want) in [(0, 5, 0), (1, 5, 5), (5, 5, 5), (6, 5, 10), (7, 0, 7)] {
        assert_eq!(judge::fits(n, step), want, "{n} by {step}");
    }
}

#[test]
fn each_proof_file_and_the_file_that_picks_it_is_held_and_read_by_its_laws() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let config = config::load(&root).expect("config");
    let gates = packs::configured(&config, &root).expect("gates");
    let holds = |g: &Gate, file: &str| {
        let law = g.law.as_ref();
        law.is_some_and(|l| l.holds.iter().any(|h| h.matches(file)))
    };
    for (name, kind) in [
        ("engine", "proofs"),
        ("model", "proofs"),
        ("engine", "props"),
    ] {
        let dir = format!("crates/gatekeeper-{name}/tests/{kind}");
        for entry in fs::read_dir(root.join(&dir)).expect("proofs") {
            let path = entry.expect("entry").path();
            if path.extension().is_none_or(|e| e != "rs") {
                continue;
            }
            let file = path.file_name().expect("name").to_string_lossy();
            let file = format!("{dir}/{file}");
            let laws: Vec<&Gate> = gates.iter().filter(|g| holds(g, &file)).collect();
            let free = kind == "props" && file.ends_with("/text.rs");
            assert!(free || !laws.is_empty(), "{file}: no law holds it");
            for law in &laws {
                assert!(law.reads(&file), "{}: paths omit {file}", law.id);
                let model =
                    ["Cargo.toml", "src/lib.rs"].map(|f| format!("crates/gatekeeper-model/{f}"));
                let reads = model.iter().all(|f| law.reads(f));
                assert!(name == "model" || reads, "{}: paths omit the model", law.id);
            }
            let text = fs::read_to_string(&path).expect("proof");
            for picked in text.lines().filter_map(|l| l.strip_prefix("mod ")) {
                let picked = format!("{dir}/{}.rs", picked.trim_end_matches(';'));
                for law in gates.iter().filter(|g| holds(g, &picked)) {
                    assert!(holds(law, &file), "{}: does not hold {file}", law.id);
                }
            }
        }
    }
}
