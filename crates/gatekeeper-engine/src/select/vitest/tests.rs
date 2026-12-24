use super::super::tests::{TESTS, repo};
use super::*;
use crate::testing::Dir;

#[test]
fn a_test_file_s_time_is_its_end_less_its_start() {
    let dir = Dir::of("vitest-times", &[]);
    let root = dir.path().canonicalize().expect("root");
    let report = format!(
        "{{\"testResults\":[{{\"name\":\"{}/a.test.ts\",\"startTime\":3000,\"endTime\":3250}}]}}",
        root.display()
    );
    dir.write("report.json", &report);
    let got = times(dir.path(), &dir.path().join("report.json")).expect("times");
    let want = BTreeMap::from([(TestFile("a.test.ts".to_owned()), Millis(250))]);
    assert_eq!(got, want);
    let none = times(dir.path(), &dir.path().join("none.json")).expect("none");
    assert!(none.is_empty());
}

#[test]
fn the_repo_s_own_vitest_lists_the_test_files() {
    let dir = repo("vitest-list");
    let missing =
        list((dir.path(), &*dir.programs), "vitest.config.ts", None).expect_err("missing");
    let said = "no vitest: [ts] install must install the repo's vitest";
    assert!(missing.0.ends_with(said), "{}", missing.0);
    dir.programs
        .ok("sh", &["install.sh"], dir.path())
        .expect("install");
    let files = |base| list((dir.path(), &*dir.programs), "vitest.config.ts", base).expect("list");
    assert_eq!(files(None), TESTS.map(|t| TestFile(t.to_owned())).into());
    assert_eq!(files(Some("base")), [TestFile(TESTS[0].to_owned())].into());
}
