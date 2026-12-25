use crate::run::{self, RunCtx};
use crate::testing::{Dir, gate as gate_of, lane};
use gatekeeper_model::{Failure, GateReport, Outcome, Platform, Shard};

fn ran(dir: &Dir, cx: &RunCtx, toml: &str, projects: &[&str]) -> (GateReport, String) {
    std::fs::create_dir_all(&cx.out).expect("out");
    let projects: Vec<String> = projects.iter().map(|p| (*p).to_owned()).collect();
    let gate = gate_of("local/g", toml);
    let report = run::gate(&gate, (Shard::ONE, None), &projects, cx).expect("ran");
    let log = dir.read(&report.log).expect("log");
    (report, log)
}

fn failed(failure: Failure) -> Outcome {
    Outcome::Failed(failure)
}

#[test]
fn a_step_s_end_is_the_gate_s() {
    let dir = Dir::of("gate-ends", &[]);
    let mut cx = lane(&dir);
    cx.tools = [
        ("yes".to_owned(), "/bin/echo".into()),
        ("gone".to_owned(), "/no/such/tool".into()),
    ]
    .into();
    let passed = Outcome::Passed { slow: false };
    let nope = failed(Failure::MissingTool("nope".to_owned()));
    for (toml, outcome, log) in [
        (
            "run = \"echo $GATEKEEPER_HOST\"\n",
            passed.clone(),
            "$ sh -c echo $GATEKEEPER_HOST sh\nlane\n",
        ),
        (
            "run = \"exit 3\"\n",
            failed(Failure::Exit(3)),
            "$ sh -c exit 3 sh\n",
        ),
        (
            "run = \"{tool:nope}\"\n",
            failed(Failure::Exit(127)),
            "no pinned tool `nope`\n",
        ),
        (
            "[[step]]\ntool = \"yes\"\nargs = [\"a\", \"{--base}\"]\n",
            passed,
            "$ /bin/echo a\na\n",
        ),
        (
            "[[step]]\ntool = \"nope\"\n",
            nope,
            "no pinned tool `nope`\n",
        ),
        (
            "[[step]]\nrun = \"exit 4\"\n[[step]]\nrun = \"echo no\"\n",
            failed(Failure::Exit(4)),
            "$ sh -c exit 4 sh\n",
        ),
        (
            "[[step]]\ncheck = \"one\"\n",
            failed(Failure::Exit(1)),
            "$ check one\nno built-in check `one`\n",
        ),
    ] {
        let (report, said) = ran(&dir, &cx, toml, &[]);
        assert_eq!((report.outcome, said.as_str()), (outcome, log), "{toml}");
        assert_eq!(report.log, "target/gatekeeper/local-g.log");
        assert_eq!(report.note, None);
    }
    let (report, said) = ran(&dir, &cx, "[[step]]\ntool = \"gone\"\n", &[]);
    assert_eq!(report.outcome, failed(Failure::Exit(127)));
    assert!(said.contains("/no/such/tool: "), "{said}");
}

#[test]
fn a_listed_finding_passes_and_a_stale_line_fails_where_it_ran() {
    let dir = Dir::of("gate-listed", &[]);
    let cx = lane(&dir);
    let file = ".gatekeeper/baseline/local-g.txt";
    let check = "[[step]]\ncheck = \"one\"\n";
    dir.write(file, "no built-in check `one`\n");
    let (report, _) = ran(&dir, &cx, check, &[]);
    assert_eq!(report.outcome, Outcome::Passed { slow: false });
    assert_eq!(report.note.as_deref(), Some("1 listed"));
    dir.write(file, "no built-in check `one`\nweb/x\n");
    let (report, log) = ran(&dir, &cx, check, &["app"]);
    assert_eq!(report.outcome, Outcome::Passed { slow: false });
    assert_eq!(report.projects, ["app"]);
    assert!(!log.contains("stale"), "{log}");
    let (report, log) = ran(&dir, &cx, check, &["web"]);
    assert_eq!(report.outcome, failed(Failure::Exit(1)));
    let stale = "stale: shrink the baseline (./.gatekeeper/run baseline local/g): web/x\n";
    assert!(log.ends_with(stale), "{log}");
}

#[test]
fn a_macos_gate_runs_on_macos_only() {
    let dir = Dir::of("gate-platform", &[]);
    let mut cx = lane(&dir);
    let run = "run = \"echo ran\"\n";
    for (toml, here, runs) in [
        ("platform = \"macos\"\n", Platform::Linux, false),
        ("platform = \"macos\"\n", Platform::Macos, true),
        ("platform = \"linux\"\n", Platform::Macos, true),
    ] {
        cx.platform = here;
        let (report, log) = ran(&dir, &cx, &format!("{toml}{run}"), &[]);
        assert_eq!(log.contains("ran\n"), runs, "{toml}");
        let cannot = failed(Failure::CannotRunHere(Platform::Macos));
        assert_eq!(report.outcome == cannot, !runs, "{toml}");
        assert_eq!(
            log.starts_with("needs macos: local/g runs on"),
            !runs,
            "{log}"
        );
    }
}

#[test]
fn a_line_is_told_its_projects_and_shard() {
    let dir = Dir::of(
        "gate-vars",
        &[("a/Cargo.toml", "[package]\nname = \"one\"\n")],
    );
    let cx = lane(&dir);
    let line = "run = \"echo '{projects}|{shard}|{cargo-packages}|{only}|'\"\n";
    let (_, log) = ran(&dir, &cx, line, &["a", "b"]);
    assert!(log.ends_with("\na b|1/1|-p one||\n"), "{log}");
}
