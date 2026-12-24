use super::*;
use crate::testing::{Dir, lane};

const SUMMARY: &str = "sum.json";

fn cov() -> Coverage {
    toml::from_str("tool = \"vitest\"\nsummary = \"sum.json\"").expect("coverage")
}

fn id(name: &str) -> GateId {
    name.to_owned().try_into().expect("id")
}

fn summary(tenths: u32) -> String {
    format!("{{\"total\":{{\"lines\":{{\"total\":1000,\"covered\":{tenths}}}}}}}")
}

fn cx(dir: &Dir, base: &str) -> RunCtx {
    let mut cx = lane(dir);
    cx.base = Some(base.to_owned());
    cx.facts.head = Some("abc".to_owned());
    cx.timings = Some(dir.path().join("entry"));
    cx
}

fn repo(name: &str) -> (Dir, String) {
    let entry = "{\"schema\":1,\"legs\":{},\"coverage\":[{\"gate\":\"ts/other\",\"lines\":100},{\"gate\":\"ts/cov\",\"lines\":716}]}";
    let dir = Dir::of(
        name,
        &[(".gitignore", "sum.json\n"), ("entry/health.json", entry)],
    );
    let base = dir.commit("base");
    (dir, base)
}

fn at(dir: &Dir, base: &str, tenths: u32) -> (String, Vec<String>) {
    dir.write(SUMMARY, &summary(tenths));
    let judged = judge(&id("ts/cov"), &cov(), &cx(dir, base)).expect("judged");
    assert_eq!(judged.lines, Tenths(tenths));
    (judged.note, judged.findings)
}

#[test]
fn a_trailer_names_the_issue_and_the_question() {
    let good = trailer(" Coverage: 71.6 → 68.0 (#12, q3) ");
    assert_eq!(good, Some(Tenths(680)));
    for bad in [
        "Coverage: 71.6 → 68.0 (#x, q3)",
        "Coverage: 71.6 → 68.0 (#12, qx)",
        "Coverage: 71.6 → 68.0 (#, q3)",
        "Coverage: 71.6 → 68.0 (#12, q)",
        "Coverage: high → 68.0 (#12, q3)",
        "71.6 → 68.0 (#12, q3)",
    ] {
        assert_eq!(trailer(bad), None, "{bad}");
    }
}

#[test]
fn coverage_may_fall_by_the_tolerance_and_no_more() {
    let (dir, base) = repo("cov-tolerance");
    let note = |lines: &str| format!("line coverage {lines} % (integration 71.6 %)");
    assert_eq!(at(&dir, &base, 716), (note("71.6"), vec![]));
    assert_eq!(at(&dir, &base, 715), (note("71.5"), vec![]));
    let under = "line coverage 71.4 % is more than 0.1 under the integration branch's 71.6 %";
    assert_eq!(at(&dir, &base, 714), (note("71.4"), vec![under.to_owned()]));
}

#[test]
fn a_deliberate_drop_holds_down_to_its_floor() {
    let (dir, base) = repo("cov-drop");
    let drop = |gate: &str| format!("gate = \"{gate}\"\nfloor = 68.0\nwhy = \"less glue\"\n");
    dir.write("ci/tests/coverage.d/a.toml", &drop("ts/cov"));
    dir.write("ci/tests/coverage.d/README.md", "not toml\n");
    dir.write("ci/tests/coverage.d/gone.toml", "not toml\n");
    dir.write(
        "ci/tests/coverage.d/other.toml",
        "gate = \"ts/other\"\nfloor = 10.0\nwhy = \" \"\n",
    );
    dir.commit("drop\n\nCoverage: 71.6 → 68.0 (#12, q3)");
    dir.git(&["rm", "-q", "ci/tests/coverage.d/gone.toml"]);
    dir.commit("gone");
    let note = |lines: &str| format!("line coverage {lines} % (integration 71.6 %)");
    let dropped = |lines| format!("{}: a deliberate drop to 68.0 %", note(lines));
    assert_eq!(at(&dir, &base, 700), (dropped("70.0"), vec![]));
    assert_eq!(at(&dir, &base, 680), (dropped("68.0"), vec![]));
    let under = "line coverage 67.9 % is more than 0.1 under the integration branch's 71.6 %";
    assert_eq!(at(&dir, &base, 679), (note("67.9"), vec![under.to_owned()]));
}

#[test]
fn a_drop_without_its_reason_or_its_trailer_is_a_finding() {
    let (dir, base) = repo("cov-bad-drop");
    let file = "ci/tests/coverage.d/a.toml";
    dir.write(
        file,
        "gate = \"ts/cov\"\nfloor = 68.0\nwhy = \"less glue\"\n",
    );
    let sha = dir.commit("drop\n\nCoverage: 71.6 → 67.0 (#12, q3)");
    let short = dir.git(&["rev-parse", "--short", &sha]);
    let no_trailer = format!(
        "{file}: its commit {short} carries no `Coverage: <old> → 68.0 (#issue, q<N>)` trailer naming the owner's decision"
    );
    assert_eq!(at(&dir, &base, 716).1, [no_trailer]);
    dir.write(file, "gate = \"ts/cov\"\nfloor = 68.0\n");
    let no_why = format!("{file}: a drop names its reason in `why`");
    assert_eq!(at(&dir, &base, 716).1, [no_why]);
}

#[test]
fn the_gate_fails_on_a_finding_and_notes_the_number() {
    let (dir, base) = repo("cov-gate");
    let gate = crate::testing::gate(
        "ts/cov",
        "needs = [\"coverage\"]\nrun = \"x\"\n[coverage]\ntool = \"vitest\"\nsummary = \"sum.json\"\n",
    );
    let run = |tenths: u32| {
        dir.write(SUMMARY, &summary(tenths));
        let (note, mut covered) = (std::cell::OnceCell::new(), None);
        let mut log = std::fs::File::create(dir.path().join("log")).expect("log");
        let ended =
            super::super::coverage(&gate, &cx(&dir, &base), &mut log, (&note, &mut covered));
        (ended.is_ok(), covered, note.into_inner().is_some())
    };
    assert_eq!(run(716), (true, Some(Tenths(716)), true));
    assert_eq!(run(600), (false, Some(Tenths(600)), true));
}
