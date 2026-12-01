use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

pub const CONFIG: &str = "packs = []\nintegration = \"staging\"\npin = \"checkout\"\n";

pub fn repo(name: &str, config: &str, gates: &[(&str, &str)]) -> PathBuf {
    let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    if root.exists() {
        fs::remove_dir_all(&root).expect("clean");
    }
    fs::create_dir_all(root.join(".gatekeeper/gates")).expect("gates dir");
    fs::write(root.join(".gatekeeper/config.toml"), config).expect("config");
    for (gate, text) in gates {
        fs::write(root.join(format!(".gatekeeper/gates/{gate}.toml")), text).expect("gate");
    }
    root
}

pub fn gk(root: &Path, args: &[&str], env: &[(&str, &str)]) -> (i32, String) {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_gatekeeper"));
    cmd.args(args)
        .current_dir(root)
        .env("XDG_CACHE_HOME", root.join("cache"));
    for var in [
        "GITHUB_ACTIONS",
        "RUNNER_ENVIRONMENT",
        "GATEKEEPER_CACHE_HIT",
        "GATEKEEPER_JOB_START",
    ] {
        cmd.env_remove(var);
    }
    cmd.envs(env.iter().copied());
    let Output {
        status,
        stdout,
        stderr,
        ..
    } = cmd.output().expect("gatekeeper runs");
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&stdout),
        String::from_utf8_lossy(&stderr)
    );
    (status.code().expect("exit code"), text)
}

pub const BAD: &str =
    "about = \"fails\"\nfix = \"make it pass\"\nbudget_secs = 5\nrun = \"echo boom; exit 3\"\n";
pub const DB: &str = "about = \"needs a database\"\nfix = \"none\"\nbudget_secs = 5\nneeds = [\"containers\"]\nrun = \"true\"\n";
pub const TS: &str = "\n[ts]\nprojects = [\".\"]\ninstall = \"true\"\n";
pub const OK: &str = "about = \"passes\"\nfix = \"none\"\nbudget_secs = 5\nrun = \"true\"\n";

pub fn three(name: &str) -> PathBuf {
    repo(name, CONFIG, &[("a-bad", BAD), ("b-db", DB), ("c-ok", OK)])
}

pub fn report(root: &Path) -> serde_json::Value {
    let text = fs::read_to_string(root.join("target/gatekeeper/report.json")).expect("report");
    serde_json::from_str(&text).expect("json")
}

pub fn binary_now_secs(root: &Path) -> u64 {
    let epoch = [("GATEKEEPER_JOB_START", "0")];
    assert_eq!(gk(root, &["check", "--gate", "local/c-ok"], &epoch).0, 0);
    report(root)["jobs"][0]["setup"].as_u64().expect("setup") / 1000
}
