use super::*;
use crate::testing::{Dir, gate, lane};
use gatekeeper_model::{Always, Change, ChangeKind, Config, Read, Widened, Workspace};

const BIN: &str = "node_modules/.bin";
const STUB: &str =
    "case \"$*\" in\n  *--changed*) cat closure.json ;;\n  *) cat universe.json ;;\nesac\n";
pub(super) const TESTS: [&str; 3] = ["pkgs/a/a.test.ts", "pkgs/b/b.test.ts", "pkgs/b/c.test.ts"];
const CONFIG: &str = "packs = []\nintegration = \"staging\"\npin = \"checkout\"\n[ts]\nprojects = [\".\"]\ninstall = \"sh install.sh\"\n[scope]\ngraphs = [\"pnpm\"]\n";
const UNIT: &str = "run = \"x {files}\"\n[select]\nvitest = \"vitest.config.ts\"\nfull = []\n";

fn listed(files: &[&str]) -> String {
    let each: Vec<String> = files
        .iter()
        .map(|f| format!("{{\"file\":\"{f}\"}}"))
        .collect();
    format!("[{}]", each.join(","))
}

pub(super) fn repo(name: &str) -> Dir {
    let install = format!(
        "mkdir -p {BIN} && printf '#!/bin/sh\\n' > {BIN}/vitest && cat stub.sh >> {BIN}/vitest && chmod +x {BIN}/vitest\n"
    );
    let dir = Dir::of(
        name,
        &[
            ("install.sh", &install),
            ("stub.sh", STUB),
            ("universe.json", &listed(&TESTS)),
            ("closure.json", &listed(&TESTS[..1])),
            ("pnpm-workspace.yaml", "packages:\n  - 'pkgs/*'\n"),
            ("pkgs/a/package.json", "{\"name\": \"a\"}"),
            ("pkgs/b/package.json", "{\"name\": \"b\"}"),
            (".gitignore", "target/\nnode_modules/\ncache/\n"),
            ("target/gatekeeper/log", ""),
        ],
    );
    for test in TESTS {
        dir.write(test, "it();\n");
    }
    dir
}

fn graph() -> Graph {
    let roots = ["pkgs/a", "pkgs/b"].map(|p| (p.to_owned(), BTreeSet::new()));
    Graph {
        projects: BTreeMap::from(roots),
    }
}

fn picked(
    cx: &RunCtx,
    trigger: Trigger,
    shard: &str,
) -> std::result::Result<Picked, Box<GateReport>> {
    let planned = Planned {
        gate: gate("local/unit", UNIT),
        decision: gatekeeper_model::Decision::Run,
        projects: Vec::new(),
    };
    let plan = Plan {
        affected: None,
        workspace: Workspace {
            graph: graph(),
            ignore: Vec::new(),
        },
        trigger,
        jobs: Vec::new(),
    };
    let shard = shard.to_owned().try_into().expect("shard");
    pick(&planned, (&plan, shard), cx).map(|p| p.expect("a [select] gate picks"))
}

fn context(dir: &Dir) -> RunCtx {
    let mut cx = lane(dir);
    cx.config = toml::from_str::<Config>(CONFIG).expect("config");
    cx
}

fn change(path: &str) -> Trigger {
    Trigger::Change(BTreeSet::from([Change {
        path: path.to_owned(),
        kind: ChangeKind::Modified,
    }]))
}

#[test]
fn a_change_picks_its_closure_and_saves_why() {
    let dir = repo("select-change");
    dir.write("target/gatekeeper/local-unit.vitest.json", "stale");
    let mut cx = context(&dir);
    cx.base = Some("base-sha".to_owned());
    let got = picked(&cx, change("pkgs/a/src.ts"), "1/1");
    let got = got.unwrap_or_else(|r| panic!("{:?}", dir.read(&r.log)));
    assert_eq!(got.files, TESTS[..1]);
    assert!(
        got.note.starts_with("selected 1 of 3 test files in "),
        "{}",
        got.note
    );
    assert!(got.note.ends_with(": closure 1"), "{}", got.note);
    let selected = &got.selected;
    assert_eq!(
        (selected.universe, selected.selected, selected.slice),
        (3, 1, 1)
    );
    assert_eq!(selected.by, BTreeMap::from([("closure".to_owned(), 1)]));
    assert_eq!(selected.full, None);
    let report = cx.out.join("local-unit.vitest.json");
    let vars = [
        ("{files}", "\"$@\"".to_owned()),
        ("{report}", report.to_string_lossy().into_owned()),
    ];
    assert_eq!(got.vars(), vars);
    assert!(!report.exists());
    let saved = dir
        .read("target/gatekeeper/local-unit.selection.json")
        .expect("saved");
    let saved: serde_json::Value = serde_json::from_str(&saved).expect("json");
    assert_eq!(saved["base"], "base-sha");
    assert_eq!(saved["files"], serde_json::json!({ TESTS[0]: ["closure"] }));
}

#[test]
fn a_full_run_is_split_by_the_recorded_times() {
    let dir = repo("select-split");
    let times = format!(
        "{{\"schema\":1,\"files\":{{\"{}\":9000,\"{}\":10,\"{}\":10}}}}",
        TESTS[0], TESTS[1], TESTS[2]
    );
    dir.write("timings/local-unit.json", &times);
    let mut cx = context(&dir);
    cx.timings = Some(dir.path().join("timings"));
    let full = |shard: &str| picked(&cx, Trigger::default(), shard).map_err(|r| dir.read(&r.log));
    let (one, two) = (full("1/2").expect("one"), full("2/2").expect("two"));
    assert_eq!(one.files, TESTS[..1]);
    assert_eq!(two.files, TESTS[1..]);
    let note = "selected all 3 test files: --all or scope full";
    assert_eq!(two.note, format!("{note} · shard 2/2 runs 2"));
    assert_eq!(full("1/1").expect("whole").note, note);
    assert!(two.selected.by.is_empty());
    assert_eq!(one.selected.digest, two.selected.digest);
}

#[test]
fn a_shard_without_a_file_is_skipped_and_a_failed_selection_fails() {
    let dir = repo("select-empty");
    let mut cx = context(&dir);
    cx.base = Some("base-sha".to_owned());
    let empty = picked(&cx, change("pkgs/a/src.ts"), "2/2")
        .err()
        .expect("empty");
    assert_eq!(empty.outcome, Outcome::Skipped(Skip::EmptyShard));
    assert!(empty.note.is_some_and(|n| n.ends_with("shard 2/2 runs 0")));
    assert_eq!(empty.selection.map(|s| s.slice), Some(0));
    dir.write("install.sh", "exit 3\n");
    let failed = picked(&cx, change("pkgs/a/src.ts"), "1/1")
        .err()
        .expect("failed");
    assert_eq!(failed.outcome, Outcome::Failed(Failure::Exit(1)));
    let log = dir.read(&failed.log).expect("log");
    let said = "the selection failed, so the gate fails: [ts] install `sh install.sh`: Exit(3)\n";
    assert!(log.ends_with(said), "{log}");
}

#[test]
fn a_selection_says_each_rule_that_picked_a_file() {
    let whys = [
        vec![Why::Closure, Why::Always(Always::Path)],
        vec![Why::Closure, Why::Reads(Read::Path("a".into()))],
        vec![Why::NamesProject("a".into())],
    ];
    let files = TESTS.map(|t| TestFile(t.to_owned())).into_iter();
    let each = files.zip(whys).map(|(t, w)| (t, w.into_iter().collect()));
    let selection = Selection::of(each.collect());
    let said = line(&selection, 9, Duration::from_millis(1500));
    let took = crate::ci::secs(Millis(1500));
    let want = "closure 2 · always 1 · readers 1 · project-readers 1";
    assert_eq!(
        said,
        format!("selected 3 of 9 test files in {took}: {want}")
    );
    let counted: Vec<_> = tally(&selection).into_iter().collect();
    let want = [
        ("always", 1),
        ("closure", 2),
        ("project-readers", 1),
        ("readers", 1),
    ];
    assert_eq!(counted, want.map(|(n, c)| (n.to_owned(), c)));
    let widened = Why::Widened(gatekeeper_model::Widen::Specifier("a".into()));
    let names = FAMILIES.iter().filter(|(_, is)| is(&widened));
    assert_eq!(names.map(|(n, _)| *n).collect::<Vec<_>>(), ["widened"]);
    let full = |why| line(&Selection::Full(why), 9, Duration::ZERO);
    let each = [
        (Full::File("a".into()), "`a` changed (full)"),
        (Full::Empty, "no rule selected a test"),
        (Full::NotAChange(Widened::NotAPullRequest), "not a change"),
        (Full::NotAChange(Widened::NoBase), "no base to diff"),
        (
            Full::NotAChange(Widened::OutsideEveryProject("a".into())),
            "`a` is outside every project",
        ),
    ];
    for (why, want) in each {
        assert_eq!(full(why), format!("selected all 9 test files: {want}"));
    }
}
