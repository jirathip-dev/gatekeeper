use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const CONFIG: &str = "packs = []\nintegration = \"staging\"\npin = \"checkout\"\n";
const SOAK: &str = "about = \"the soak tests\"\nfix = \"fix the test the log names\"\nbudget_secs = 5\nwhen = \"nightly\"\nrun = \"true\"\n";
const UNIT: &str = "about = \"the unit tests\"\nfix = \"none\"\nbudget_secs = 5\nrun = \"true\"\n";

fn repo(name: &str) -> PathBuf {
    let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    if root.exists() {
        fs::remove_dir_all(&root).expect("clean");
    }
    fs::create_dir_all(root.join(".gatekeeper/gates")).expect("gates dir");
    fs::write(root.join(".gatekeeper/config.toml"), CONFIG).expect("config");
    fs::write(root.join(".gatekeeper/gates/soak.toml"), SOAK).expect("soak gate");
    fs::write(root.join(".gatekeeper/gates/unit.toml"), UNIT).expect("unit gate");
    root
}

fn check(root: &Path, flags: &[&str]) -> String {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_gatekeeper"));
    cmd.arg("check")
        .args(flags)
        .current_dir(root)
        .env("XDG_CACHE_HOME", root.join("cache"))
        .env_remove("GATEKEEPER_JOB_START");
    let out = cmd.output().expect("gatekeeper runs");
    let text =
        String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(0), "{text}");
    text
}

fn line<'a>(out: &'a str, gate: &str) -> &'a str {
    let find = out
        .lines()
        .find(|l| l.split_whitespace().nth(1) == Some(gate));
    find.unwrap_or_else(|| panic!("no line for {gate} in\n{out}"))
}

#[test]
fn a_pull_request_and_a_lane_skip_a_nightly_gate_with_its_reason() {
    let root = repo("nightly-skipped");
    for (who, flags) in [("lane", &[][..]), ("pull request", &["--ci", "--pr", "7"])] {
        let out = check(&root, flags);
        let soak = line(&out, "local/soak");
        assert!(soak.starts_with("skip  "), "{who}: {soak}");
        assert!(
            soak.ends_with("a nightly gate: it runs with `check --nightly`"),
            "{who}: {soak}"
        );
        assert!(
            line(&out, "local/unit").starts_with("ok    "),
            "{who}: {out}"
        );
    }
}

#[test]
fn a_nightly_run_runs_only_nightly_gates() {
    let root = repo("nightly-scheduled");
    let out = check(&root, &["--ci", "--nightly"]);
    assert!(line(&out, "local/soak").starts_with("ok    "), "{out}");
    let unit = line(&out, "local/unit");
    assert!(unit.starts_with("skip  "), "{unit}");
    assert!(
        unit.ends_with("a `--nightly` run runs nightly gates only"),
        "{unit}"
    );
}
