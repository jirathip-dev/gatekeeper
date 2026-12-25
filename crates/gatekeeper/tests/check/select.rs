use crate::shell::Fake;
use crate::support::{Root, executable, folder, git, gk_with, write};
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

const CONFIG: &str = "packs = [\"ts\"]\nintegration = \"staging\"\npin = \"checkout\"\n\n[ts]\nprojects = [\".\"]\ninstall = \"true\"\n\n[scope]\ngraphs = [\"pnpm\"]\n";
const UNIT: &str = "about = \"unit\"\nfix = \"fix the test\"\nbudget_secs = 30\nrun = \"printf '%s\\\\n' {files} > ran.txt\"\n\n[select]\nvitest = \"vitest.config.ts\"\nfull = []\n";
const SHARDED: &str = "about = \"unit\"\nfix = \"fix the test\"\nbudget_secs = 30\nshards = 2\nrun = \"sh report.sh {report} {files}\"\n\n[select]\nvitest = \"vitest.config.ts\"\nfull = []\n";
const STUB: &str = "the fake `vitest` stands in for it\n";
const FAKES: [(&str, Fake); 2] = [("vitest", vitest), ("report.sh", report)];

fn vitest(args: &[String], root: &Path, _: &BTreeMap<String, String>) -> (i32, String) {
    let bin = root.join("node_modules/.bin");
    if read(&bin, "vitest") != STUB {
        return (1, "boom: vitest crashed\n".into());
    }
    let calls = fs::read_to_string(bin.join("args.txt")).unwrap_or_default();
    write(&bin, "args.txt", &(calls + &args.join(" ") + "\n"));
    let list = if args.iter().any(|a| a == "--changed") {
        "closure.json"
    } else {
        "universe.json"
    };
    (0, read(&bin, list))
}

fn report(args: &[String], root: &Path, _: &BTreeMap<String, String>) -> (i32, String) {
    let (out, files) = args.split_first().expect("a report");
    let ran: String = files.iter().flat_map(|f| [f, "\n"]).collect();
    write(root, "ran.txt", &ran);
    let took = |f: &str| match f.rsplit('/').next() {
        Some("a.test.ts") => 1100,
        Some("b.test.ts") => 1200,
        _ => 1300,
    };
    let results = files.iter().map(|f| {
        let name = root.join(f);
        serde_json::json!({"name": name, "startTime": 1000, "endTime": took(f)})
    });
    let results: Vec<_> = results.collect();
    let report = serde_json::json!({ "testResults": results });
    fs::write(out, report.to_string()).expect("report");
    (0, String::new())
}

fn listed(files: &[&str]) -> String {
    let entries: Vec<String> = files
        .iter()
        .map(|f| format!("{{\"file\":\"{f}\"}}"))
        .collect();
    format!("[{}]", entries.join(","))
}

fn repo(name: &str, tests: &[&str], (stub, unit): (&str, &str)) -> (Root, String) {
    let root = folder(name);
    write(&root, ".gatekeeper/config.toml", CONFIG);
    write(&root, ".gatekeeper/gates/unit.toml", unit);
    write(&root, ".gitignore", "target/\nnode_modules/\ncache/\n");
    write(&root, "pnpm-workspace.yaml", "packages:\n  - 'pkgs/*'\n");
    write(&root, "pkgs/a/package.json", "{\"name\": \"a\"}");
    write(&root, "pkgs/b/package.json", "{\"name\": \"b\"}");
    write(&root, "vitest.config.ts", "export default {};\n");
    for test in tests {
        write(&root, test, "import { it } from 'vitest';\n");
    }
    let bin = root.join("node_modules/.bin");
    write(&root, "node_modules/.bin/vitest", stub);
    executable(&bin.join("vitest"));
    fs::write(bin.join("universe.json"), listed(tests)).expect("universe");
    git(&root, &["init", "-q"]);
    git(&root, &["add", "-A"]);
    git(&root, &["commit", "-q", "-m", "base"]);
    let base = git(&root, &["rev-parse", "HEAD"]);
    (root, base)
}

fn gk(root: &Root, args: &[&str]) -> (i32, String) {
    gk_with(root, args, &[], &FAKES)
}

fn read(root: &Path, path: &str) -> String {
    fs::read_to_string(root.join(path)).unwrap_or_else(|e| panic!("{path}: {e}"))
}

#[test]
fn check_prints_the_selection_and_writes_the_list() {
    let tests = [
        "pkgs/a/a.test.ts",
        "pkgs/b/b.test.ts",
        "pkgs/b/conf.test.ts",
    ];
    let (root, base) = repo("select-check", &tests, (STUB, UNIT));
    write(
        &root,
        "pkgs/b/conf.test.ts",
        "readFileSync(join(docs, 'conf.toml'));\n",
    );
    write(&root, "pkgs/a/a.ts", "export const a = 1;\n");
    write(&root, "docs/conf.toml", "x = 1\n");
    git(&root, &["add", "-A"]);
    git(&root, &["commit", "-q", "-m", "change"]);
    let closure = listed(&["pkgs/a/a.test.ts"]);
    fs::write(root.join("node_modules/.bin/closure.json"), closure).expect("closure");
    let (code, out) = gk(&root, &["check", "--gate", "local/unit", "--base", &base]);
    assert_eq!(code, 0, "{out}");
    let line = "      selected 2 of 3 test files in ";
    let at = out
        .find(line)
        .unwrap_or_else(|| panic!("no selection line in\n{out}"));
    let rest = out[at..].lines().next().expect("line");
    assert!(rest.ends_with("s: closure 1 · readers 1"), "{rest}");
    assert!(
        out.contains("      list: target/gatekeeper/local-unit.selection.json"),
        "{out}"
    );
    let args = read(&root, "node_modules/.bin/args.txt");
    let calls: Vec<&str> = args.lines().collect();
    let all = "list --filesOnly --json --passWithNoTests --config vitest.config.ts";
    assert_eq!(
        calls,
        [all.to_owned(), format!("{all} --changed {base}")],
        "{args}"
    );
    let json: serde_json::Value =
        serde_json::from_str(&read(&root, "target/gatekeeper/local-unit.selection.json"))
            .expect("json");
    let files = serde_json::json!({
        "pkgs/a/a.test.ts": ["closure"],
        "pkgs/b/conf.test.ts": [{ "reads": { "basename": "docs/conf.toml" } }],
    });
    assert_eq!(json["files"], files, "{json}");
    assert_eq!(json["universe"], 3, "{json}");
    assert_eq!(json["base"], base.as_str(), "{json}");
    let ran = read(&root, "ran.txt");
    assert_eq!(ran, "pkgs/a/a.test.ts\npkgs/b/conf.test.ts\n");
}

#[test]
fn files_are_passed_as_arguments() {
    let dir = "a-long-enough-directory-name/".repeat(6);
    let tests: Vec<String> = (0..700)
        .map(|i| format!("pkgs/a/src/{dir}test-{i:05}.test.ts"))
        .collect();
    let names: Vec<&str> = tests.iter().map(String::as_str).collect();
    let (root, _) = repo("select-arguments", &names, (STUB, UNIT));
    let (code, out) = gk(&root, &["check", "--gate", "local/unit", "--all"]);
    assert_eq!(code, 0, "{out}");
    assert!(
        out.contains("      selected all 700 test files: --all or scope full"),
        "{out}"
    );
    let ran = read(&root, "ran.txt");
    let mut want = tests.clone();
    want.sort();
    assert_eq!(ran.lines().collect::<Vec<_>>(), want);
    assert!(ran.len() > 128 * 1024, "the list fits in one argument");
}

#[test]
fn a_failed_list_fails_the_gate() {
    let stub = "a vitest that crashes\n";
    let (root, base) = repo("select-failed", &["pkgs/a/a.test.ts"], (stub, UNIT));
    write(&root, "pkgs/a/a.ts", "export const a = 1;\n");
    let (code, out) = gk(&root, &["check", "--gate", "local/unit", "--base", &base]);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("FAIL  local/unit"), "{out}");
    assert!(out.contains("boom: vitest crashed"), "{out}");
    assert!(
        out.contains("log: target/gatekeeper/local-unit.select.log"),
        "{out}"
    );
    assert!(
        !root.join("ran.txt").exists(),
        "the gate's line ran:\n{out}"
    );
}

#[test]
fn a_sharded_select_gate_needs_a_report() {
    let unit = SHARDED.replace("sh report.sh {report} {files}", "sh report.sh {files}");
    let (root, _) = repo("select-no-report", &["pkgs/a/a.test.ts"], (STUB, &unit));
    let (code, out) = gk(&root, &["check", "--gate", "local/unit", "--all"]);
    assert_eq!(code, 2, "{out}");
    assert!(
        out.contains("a sharded [select] gate needs `{report}` in `run`"),
        "{out}"
    );
    assert!(
        !root.join("ran.txt").exists(),
        "the gate's line ran:\n{out}"
    );
}

fn shard(root: &Root, index: u32, timings: Option<&str>) -> String {
    let at = format!("{index}/2");
    let mut args = vec!["check", "--gate", "local/unit", "--shard", &at, "--all"];
    args.extend(timings.iter().flat_map(|t| ["--timings", *t]));
    let (code, out) = gk(root, &args);
    assert_eq!(code, 0, "{out}");
    read(root, "ran.txt")
}

#[test]
fn a_sharded_select_gate_splits_by_the_times_in_timings() {
    let tests = ["pkgs/a/a.test.ts", "pkgs/b/b.test.ts", "pkgs/b/c.test.ts"];
    let (root, _) = repo("select-timings", &tests, (STUB, SHARDED));
    assert_eq!(
        shard(&root, 1, None),
        "pkgs/a/a.test.ts\npkgs/b/c.test.ts\n"
    );
    assert_eq!(shard(&root, 2, None), "pkgs/b/b.test.ts\n");
    let files = serde_json::json!({
        "pkgs/a/a.test.ts": 100, "pkgs/b/b.test.ts": 200, "pkgs/b/c.test.ts": 300,
    });
    let times = serde_json::json!({ "schema": 1, "files": files });
    write(&root, "timings/local-unit.json", &times.to_string());
    assert_eq!(shard(&root, 1, Some("timings")), "pkgs/b/c.test.ts\n");
}

#[test]
fn an_empty_shard_is_skipped_and_passes() {
    let (root, _) = repo("select-empty-shard", &["pkgs/a/a.test.ts"], (STUB, SHARDED));
    let args = ["check", "--gate", "local/unit", "--shard", "2/2", "--all"];
    let (code, out) = gk(&root, &args);
    assert_eq!(code, 0, "{out}");
    assert!(
        out.contains("no selected test file fell in this shard"),
        "{out}"
    );
    assert!(
        !root.join("ran.txt").exists(),
        "the gate's line ran:\n{out}"
    );
}
