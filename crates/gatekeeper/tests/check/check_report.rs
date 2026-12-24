use crate::support::{CONFIG, gk, repo};
use std::path::PathBuf;

const LOUD: &str = "about = \"fails loudly\"\nfix = \"quiet it\"\nbudget_secs = 5\nrun = \"seq -f 'line%g' 7; exit 1\"\n";

fn loud(name: &str, report: &str) -> PathBuf {
    repo(name, &format!("{CONFIG}{report}"), &[("loud", LOUD)])
}

fn printed(out: &str) -> Vec<&str> {
    out.lines()
        .skip_while(|l| !l.starts_with("FAIL  local/loud"))
        .skip(1)
        .take_while(|l| !l.starts_with("      fix: "))
        .map(str::trim)
        .collect()
}

fn more(n: usize) -> String {
    format!("… {n} more lines: target/gatekeeper/local-loud.log")
}

#[test]
fn bug_347_a_failed_gate_prints_every_log_line_by_default() {
    let root = loud("report-default", "");
    let (code, out) = gk(&root, &["check"], &[]);
    assert_eq!(code, 1, "{out}");
    let block = printed(&out);
    assert_eq!(block.len(), 8, "{out}");
    assert!(block[0].starts_with("$ "), "{out}");
    let all: Vec<String> = (1..=7).map(|i| format!("line{i}")).collect();
    assert_eq!(block[1..], all, "{out}");
    assert!(!out.contains("more lines"), "{out}");
}

#[test]
fn a_numeric_limit_prints_that_many_lines_then_the_count_left_out_and_the_log() {
    let root = loud("report-limit", "\n[report]\nfail_lines = 3\n");
    let (code, out) = gk(&root, &["check"], &[]);
    assert_eq!(code, 1, "{out}");
    let block = printed(&out);
    assert_eq!(block.len(), 4, "{out}");
    assert_eq!(block[1..3], ["line1", "line2"], "{out}");
    assert_eq!(block[3], more(5), "{out}");
}

#[test]
fn the_flag_overrides_the_config_for_one_run() {
    let root = loud("report-override", "\n[report]\nfail_lines = 3\n");
    let (code, out) = gk(&root, &["check", "--fail-lines", "5"], &[]);
    assert_eq!(code, 1, "{out}");
    let block = printed(&out);
    assert_eq!(block.len(), 6, "{out}");
    assert_eq!(block[5], more(3), "{out}");
    let (code, out) = gk(&root, &["check", "--fail-lines", "all"], &[]);
    assert_eq!(code, 1, "{out}");
    assert_eq!(printed(&out).len(), 8, "{out}");
    assert!(!out.contains("more lines"), "{out}");
    let (code, out) = gk(&root, &["check", "--fail-lines", "lots"], &[]);
    assert_eq!(code, 2, "{out}");
    assert!(out.contains("--fail-lines"), "{out}");
}
