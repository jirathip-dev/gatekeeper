use super::super::flaky::{entries, read};
use super::*;
use crate::testing::{Dir, gate};
use gatekeeper_model::{GateReport, Host, Lines, Outcome, Tenths, TestId, TestsConfig};

fn id(name: &str) -> gatekeeper_model::GateId {
    name.to_owned().try_into().expect("id")
}

fn report(name: &str, took: u64, coverage: Option<u32>) -> GateReport {
    let mut out = GateReport::unrun(
        &gate(name, "run = \"x\"\n"),
        Outcome::Passed { slow: false },
    );
    out.took = Millis(took);
    out.coverage = coverage.map(Tenths);
    out
}

fn job(leg: &str, setup: u64, gates: Vec<GateReport>) -> JobReport {
    JobReport {
        leg: leg.to_owned(),
        shard: toml::from_str::<BTreeMap<String, gatekeeper_model::Shard>>("s = \"1/1\"")
            .expect("shard")["s"],
        host: Host::Ci { warm_cache: false },
        setup: Millis(setup),
        gates,
    }
}

#[test]
fn a_leg_warns_when_it_is_a_fifth_and_half_a_minute_slower() {
    let said = |now, was| leg("rust", Millis(now), Some(&Millis(was)));
    assert_eq!(leg("rust", Millis(65_400), None), "rust 1m05s");
    assert_eq!(said(360_000, 300_000), "rust 6m00s (integration 5m00s)");
    assert_eq!(said(350_000, 300_000), "rust 5m50s (integration 5m00s)");
    assert_eq!(
        said(361_000, 300_000),
        "rust 6m01s (integration 5m00s) WARN +20%"
    );
    assert_eq!(said(90_000, 60_000), "rust 1m30s (integration 1m00s)");
    assert_eq!(
        said(91_000, 60_000),
        "rust 1m31s (integration 1m00s) WARN +51%"
    );
    assert_eq!(said(200_000, 300_000), "rust 3m20s (integration 5m00s)");
}

#[test]
fn done_keeps_the_slowest_job_of_a_leg_and_every_coverage() {
    let old = "{\"schema\":1,\"legs\":{\"rust\":60000},\"coverage\":[{\"gate\":\"rust/a\",\"lines\":500},{\"gate\":\"ts/kept\",\"lines\":100}]}";
    let dir = Dir::of("done", &[("in/health.json", old)]);
    let jobs = [
        job(
            "rust",
            1_000,
            vec![
                report("rust/a", 60_000, Some(612)),
                report("rust/b", 5_000, None),
            ],
        ),
        job("rust", 2_000, vec![report("rust/c", 3_000, Some(400))]),
    ];
    let (entry, out) = (dir.path().join("in"), dir.path().join("out"));
    let text = done(&jobs, Some(&entry), Some(&out)).expect("done");
    let said = "legs: rust 1m06s (integration 1m00s)\ncoverage: rust/a 61.2 % (integration 50.0 %) · rust/c 40.0 % (no integration number)";
    assert_eq!(text, said);
    let health: Health =
        serde_json::from_str(&dir.read("out/health.json").expect("health")).expect("json");
    assert_eq!(
        health.legs,
        BTreeMap::from([("rust".to_owned(), Millis(66_000))])
    );
    let kept: Vec<_> = health
        .coverage
        .iter()
        .map(|c| (c.gate.clone(), c.lines.0))
        .collect();
    assert_eq!(
        kept,
        [
            (id("ts/kept"), 100),
            (id("rust/a"), 612),
            (id("rust/c"), 400)
        ]
    );
    let bare = done(&[job("ts", 1_000, vec![])], None, None).expect("done");
    assert_eq!(bare, "legs: ts 0m01s");
}

#[test]
fn done_leaves_a_ready_entry_for_every_flaky_test() {
    let dir = Dir::of(
        "done-flaky",
        &[("out/flaky/old.toml", ""), ("out/flaky.json", "[]")],
    );
    let out = dir.path().join("out");
    let mut seen = report("rust/tests", 1_000, None);
    seen.flaky.push(Sighting {
        test: TestId("demo-app tests::Adds".to_owned()),
        sha: "0123456789abc".to_owned(),
        on: "2026-07-01".parse().expect("date"),
        gate: id("rust/tests"),
        passed_on_rerun: 1,
    });
    let text = done(&[job("rust", 0, vec![seen])], None, Some(&out)).expect("done");
    let said = "legs: rust 0m01s\nflaky at 0123456: demo-app tests::Adds in rust/tests failed, then passed 1 of 2 reruns\n  list it: ci/tests/flaky.d/demo-app-tests-adds.toml (in the artifact gates-done, under flaky/)";
    assert_eq!(text, said);
    assert_eq!(dir.read("out/flaky/old.toml"), None);
    let entry = dir
        .read("out/flaky/demo-app-tests-adds.toml")
        .expect("entry");
    let want = "sha = \"0123456789abc\"\nsince = \"2026-07-01\"\ntest = \"demo-app tests::Adds\"\n";
    assert_eq!(entry, want);
    assert!(
        dir.read("out/flaky.json")
            .expect("json")
            .contains("demo-app tests::Adds")
    );
    done(&[job("rust", 0, vec![])], None, Some(&out)).expect("done");
    assert_eq!(dir.read("out/flaky.json"), None);
}

#[test]
fn a_flaky_entry_is_read_from_its_toml_file() {
    let good = "test = \"demo adds\"\nsince = \"2026-07-01\"\nsha = \"abc\"\n";
    let dir = Dir::of(
        "flaky-read",
        &[
            ("ci/tests/flaky.d/b.toml", "test = 1\n"),
            ("ci/tests/flaky.d/a.toml", good),
            ("ci/tests/flaky.d/README.md", good),
        ],
    );
    let files: Vec<_> = read(dir.path())
        .into_iter()
        .map(|(f, e)| (f, e.is_ok()))
        .collect();
    let at = |name: &str| format!("ci/tests/flaky.d/{name}.toml");
    assert_eq!(files, [(at("a"), true), (at("b"), false)]);
    let tests: Vec<TestId> = entries(dir.path()).into_iter().map(|e| e.test).collect();
    assert_eq!(tests, [TestId("demo adds".to_owned())]);
}

#[test]
fn a_repo_s_ceilings_and_line_totals_are_read_from_its_files() {
    let dir = Dir::of(
        "health-read",
        &[
            ("ci/tests/ratio.d/b.toml", "ceiling = 1.05\n"),
            ("ci/tests/ratio.d/a.toml", "ceiling = 1.10\n"),
            ("src/a.rs", "fn a() {}\nfn b() {}\n"),
            ("tests/a.rs", "fn t() {}\n"),
            ("notes.md", "words\n"),
        ],
    );
    let ceilings = super::super::ratchet::read(dir.path()).expect("ceilings");
    let ceilings: Vec<_> = ceilings
        .iter()
        .map(|(f, c)| (f.as_str(), c.ceiling.hundredths()))
        .collect();
    assert_eq!(
        ceilings,
        [
            ("ci/tests/ratio.d/a.toml", 110),
            ("ci/tests/ratio.d/b.toml", 105)
        ]
    );
    let files = ["src/a.rs", "tests/a.rs", "notes.md"].into_iter();
    let totals = super::super::totals(dir.path(), files, &TestsConfig::default());
    assert_eq!(totals, Lines { test: 1, src: 2 });
}
