use crate::ci;
use crate::support::{CONFIG, DB, OK, TS, gk, repo, three};
use std::fs;
use std::time::{SystemTime, UNIX_EPOCH};

#[test]
fn every_gate_runs_after_one_fails_and_the_failure_prints_its_fix_and_log() {
    let root = three("check-three");
    let (code, out) = gk(&root, &["check"], &[]);
    assert_eq!(code, 1, "{out}");
    for line in [
        "FAIL  local/a-bad",
        "      boom",
        "      fix: make it pass",
        "log: target/gatekeeper/local-a-bad.log   rerun: ./.gatekeeper/run check --gate local/a-bad",
        "ok    local/c-ok",
        "1 failed: local/a-bad",
    ] {
        assert!(out.contains(line), "missing `{line}` in\n{out}");
    }
    let log = fs::read_to_string(root.join("target/gatekeeper/local-a-bad.log")).expect("log");
    assert!(log.contains("boom"));
}

#[test]
fn a_skip_prints_its_reason_and_ci_runs_what_a_lane_skips() {
    let root = three("check-skip");
    let (_, lane) = gk(&root, &["check"], &[]);
    let skip = lane
        .lines()
        .find(|l| l.starts_with("skip  local/b-db"))
        .expect("skip line");
    assert!(
        skip.ends_with("CI only on a lane's host: needs containers"),
        "{skip}"
    );
    let ci = [
        ("GITHUB_ACTIONS", "true"),
        ("RUNNER_ENVIRONMENT", "github-hosted"),
        ("GATEKEEPER_CACHE_HIT", "true"),
    ];
    let (_, hosted) = gk(&root, &["check"], &ci);
    assert!(hosted.contains("ok    local/b-db"), "{hosted}");
}

#[test]
fn a_quiet_host_gate_is_ci_only_and_a_run_reading_ci_is_refused() {
    let bench = DB.replace("containers", "quiet-host");
    let root = repo("check-quiet", CONFIG, &[("bench", &bench)]);
    let (code, out) = gk(&root, &["check"], &[]);
    assert_eq!(code, 0, "{out}");
    assert!(
        out.contains("skip  local/bench")
            && out.contains("CI only on a lane's host: needs a quiet host"),
        "{out}"
    );
    for run in [
        "if [ -z \\\"${CI:-}\\\" ]; then exit 0; fi; true",
        "[ \\\"$GITHUB_ACTIONS\\\" = true ] || exit 0",
    ] {
        let gate = OK.replace("run = \"true\"", &format!("run = \"{run}\""));
        let root = repo("check-reads-ci", CONFIG, &[("bench", &gate)]);
        let (code, out) = gk(&root, &["check"], &[]);
        assert_eq!(code, 2, "{out}");
        assert!(
            out.contains("bench.toml") && out.contains("needs = [\"quiet-host\"]"),
            "{out}"
        );
    }
    let ci = OK.replace("run = \"true\"", "run = \"echo $CIRCLE $GATEKEEPER_HOST\"");
    let root = repo("check-reads-host", CONFIG, &[("unit", &ci)]);
    assert_eq!(gk(&root, &["check"], &[]).0, 0);
}

#[test]
fn a_passing_run_exits_0_and_reports_the_setup_time() {
    let root = three("check-setup");
    let start = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("clock")
        .as_secs()
        - 7;
    let (code, out) = gk(
        &root,
        &["check", "--gate", "local/c-ok"],
        &[("GATEKEEPER_JOB_START", &start.to_string())],
    );
    assert_eq!(code, 0, "{out}");
    let report: serde_json::Value = serde_json::from_str(
        &fs::read_to_string(root.join("target/gatekeeper/report.json")).expect("report"),
    )
    .expect("json");
    let setup = report["jobs"][0]["setup"].as_u64().expect("setup");
    assert!(setup >= 7000, "{report}");
    assert_eq!(report["jobs"][0]["gates"][0]["id"], "local/c-ok");
}

#[test]
fn usage_and_config_errors_exit_2() {
    let root = three("check-usage");
    assert_eq!(gk(&root, &["check", "--gate", "local/nope"], &[]).0, 2);
    assert_eq!(gk(&root, &["check", "--frobnicate"], &[]).0, 2);
    assert_eq!(gk(&root, &["nope"], &[]).0, 2);
    let typo = repo(
        "check-typo",
        &format!("{CONFIG}pakcs = []\n"),
        &[("c-ok", OK)],
    );
    let (code, out) = gk(&typo, &["check"], &[]);
    assert_eq!(code, 2);
    assert!(out.contains("pakcs"), "{out}");
    let ts_alone = "integration = \"staging\"\npin = \"checkout\"\npacks = [\"ts\"]\n";
    for (name, config) in [
        ("check-ts-no-table", ts_alone.to_owned()),
        ("check-ts-no-pack", format!("{CONFIG}{TS}")),
    ] {
        let (code, out) = gk(&repo(name, &config, &[]), &["list"], &[]);
        assert_eq!(code, 2, "{out}");
        assert!(out.contains("go together"), "{out}");
    }
    let swift = "integration = \"staging\"\npin = \"checkout\"\npacks = [\"swift\"]\n";
    for (name, config, says) in [
        ("check-swift-no-table", swift.to_owned(), "go together"),
        (
            "check-swift-no-package",
            format!("{swift}[swift]\nsources = [\"Sources\"]\n"),
            "at least one of packages or projects",
        ),
        (
            "check-tools-unpinned",
            format!("{CONFIG}[tools]\ndrover = \"bin/drover\"\n"),
            "[tools] drover is no pinned tool",
        ),
    ] {
        let (code, out) = gk(&repo(name, &config, &[]), &["list"], &[]);
        assert_eq!(code, 2, "{out}");
        assert!(out.contains(says), "{out}");
    }
}

#[test]
fn a_select_gate_is_refused_where_it_cannot_select() {
    let head = "about = \"unit\"\nfix = \"none\"\nbudget_secs = 5\n";
    let table = "\n[select]\nvitest = \"vitest.config.ts\"\nfull = []\n";
    let run = "run = \"vitest run {files}\"\n";
    for (name, gate, says) in [
        (
            "select-steps",
            format!("{head}[[step]]\n{run}{table}"),
            "[select] runs one `run` line",
        ),
        (
            "select-projects",
            format!("{head}{run}projects = [\"apps/*\"]\n{table}"),
            "give [select] or `projects`",
        ),
        (
            "select-no-files",
            format!("{head}run = \"vitest run\"\n{table}"),
            "[select] needs `{files}`",
        ),
        (
            "select-sharded",
            format!("{head}{run}shards = {{ hosted = 2, self-hosted = 1 }}\n{table}"),
            "needs `{report}`",
        ),
        (
            "select-unconfigured",
            format!("{head}{run}{table}"),
            "local/unit: [select] needs [ts] and [scope]",
        ),
    ] {
        let (code, out) = gk(&repo(name, CONFIG, &[("unit", &gate)]), &["list"], &[]);
        assert_eq!(code, 2, "{name}: {out}");
        assert!(out.contains(says), "{name}: {out}");
    }
}

#[test]
fn list_prints_the_planned_gates_with_budgets() {
    let root = three("list");
    let (code, out) = gk(&root, &["list"], &[]);
    assert_eq!(code, 0);
    assert!(
        out.lines()
            .any(|l| l.starts_with("local/a-bad") && l.contains("5s  fails")),
        "{out}"
    );
    let (code, json) = gk(&root, &["list", "--json"], &[]);
    assert_eq!(code, 0);
    let plan: serde_json::Value = serde_json::from_str(&json).expect("json");
    assert_eq!(plan["jobs"][0]["gates"].as_array().map(Vec::len), Some(3));
}

#[test]
fn ci_plan_emits_one_leg_per_pack_and_done_fails_a_missing_or_failed_report() {
    let root = repo("ci", CONFIG, &[("c-ok", OK)]);
    let (code, plan) = gk(&root, &["ci", "plan"], &[]);
    assert_eq!(code, 0);
    assert_eq!(
        plan.trim(),
        "matrix={\"include\":[{\"after\":\"\",\"artifact\":\"gates-local\",\"leg\":\"local\",\"node\":false,\"results-integration\":\"\",\"results-own\":\"\",\"results-save\":\"\",\"results-tier\":\"\",\"runs-on\":\"ubuntu-latest\",\"rust\":true,\"shard\":\"\"}]}\nafter={\"include\":[]}\ntimings-save="
    );
    let ts = repo(
        "ci-ts",
        &format!("{}{TS}", CONFIG.replace("[]", "[\"ts\"]")),
        &[],
    );
    let (code, plan) = gk(&ts, &["ci", "plan"], &[]);
    assert_eq!(code, 0, "{plan}");
    assert_eq!(
        plan.trim(),
        "matrix={\"include\":[{\"after\":\"\",\"artifact\":\"gates-ts\",\"leg\":\"ts\",\"node\":true,\"results-integration\":\"\",\"results-own\":\"\",\"results-save\":\"\",\"results-tier\":\"\",\"runs-on\":\"ubuntu-latest\",\"rust\":true,\"shard\":\"\"}]}\nafter={\"include\":[]}\ntimings-save="
    );
    let reports = root.join("reports");
    let (code, out) = gk(&root, &["ci", "done", "--reports", "reports"], &[]);
    assert_eq!(code, 1);
    assert!(out.contains("job local: no report"), "{out}");
    let start = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("clock")
        .as_secs()
        - 3;
    let ci = [
        ("GITHUB_ACTIONS", "true"),
        ("GATEKEEPER_JOB_START", &start.to_string()),
    ];
    assert_eq!(gk(&root, &["check", "--pack", "local"], &ci).0, 0);
    fs::create_dir_all(reports.join("gates-local")).expect("reports");
    let report = fs::read_to_string(root.join("target/gatekeeper/report.json")).expect("report");
    fs::write(reports.join("gates-local/report.json"), &report).expect("copy");
    let (code, table) = gk(&root, &["ci", "done", "--reports", "reports"], &[]);
    assert_eq!(code, 0, "{table}");
    let row = table
        .lines()
        .find(|l| l.contains("local/c-ok"))
        .expect("row");
    let secs = row
        .strip_prefix("| local | github-hosted (cold cache) | ")
        .and_then(|rest| rest.split_once("s |"))
        .and_then(|(secs, _)| secs.parse::<f64>().ok());
    assert!(secs.is_some(), "{row}");
    if ci::in_ci() {
        assert!(
            row.starts_with("| local | github-hosted (cold cache) | 3."),
            "{row}"
        );
    } else {
        eprintln!("ci done row: {row}; its 3 s start asserted in CI only");
    }
    let mut over: serde_json::Value = serde_json::from_str(&report).expect("json");
    over["jobs"][0]["gates"][0]["outcome"] = "over-budget".into();
    fs::write(reports.join("gates-local/report.json"), over.to_string()).expect("over");
    let (code, out) = gk(&root, &["ci", "done", "--reports", "reports"], &[]);
    assert_eq!(code, 1);
    assert!(out.contains("FAIL local/c-ok: OVER"), "{out}");
}
