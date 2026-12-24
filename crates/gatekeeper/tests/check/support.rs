use std::cell::RefCell;
use std::ffi::OsString;
use std::fs;
use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;

pub use crate::memory::{Root, git};
use crate::shell::{Fake, Shell};
use gatekeeper::Caller;

pub const CONFIG: &str = "packs = []\nintegration = \"staging\"\npin = \"checkout\"\n";

/// An empty folder of the test's own.
pub fn folder(name: &str) -> Root {
    let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    if root.exists() {
        fs::remove_dir_all(&root).expect("clean");
    }
    fs::create_dir_all(&root).expect("dir");
    Root::at(&root)
}

pub fn write(root: &Path, path: &str, text: &str) {
    let path = root.join(path);
    fs::create_dir_all(path.parent().expect("parent")).expect("dir");
    fs::write(path, text).expect("write");
}

pub fn executable(path: &Path) {
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).expect("chmod");
}

pub fn repo(name: &str, config: &str, gates: &[(&str, &str)]) -> Root {
    let root = folder(name);
    fs::create_dir_all(root.join(".gatekeeper/gates")).expect("gates dir");
    write(&root, ".gatekeeper/config.toml", config);
    for (gate, text) in gates {
        write(&root, &format!(".gatekeeper/gates/{gate}.toml"), text);
    }
    root
}

/// Calls the command line in this process over the root's repo in memory.
pub fn gk(root: &Root, args: &[&str], env: &[(&str, &str)]) -> (i32, String) {
    gk_with(root, args, env, &[])
}

/// [`gk`] with a stand-in for some programs.
pub fn gk_with(
    root: &Root,
    args: &[&str],
    env: &[(&str, &str)],
    fakes: &[(&'static str, Fake)],
) -> (i32, String) {
    let cache = root.join("cache").to_string_lossy().into_owned();
    let mut env: Vec<(String, String)> = env
        .iter()
        .map(|(k, v)| ((*k).into(), (*v).into()))
        .collect();
    env.insert(0, ("XDG_CACHE_HOME".into(), cache));
    let (out, err) = (RefCell::new(String::new()), RefCell::new(String::new()));
    let args: Vec<String> = args.iter().map(|a| (*a).to_owned()).collect();
    let caller = Caller {
        root: root.to_path_buf(),
        repo: root.repo.clone(),
        var: &|name| {
            let last = env.iter().rev().find(|(k, _)| k == name);
            last.map(|(_, v)| OsString::from(v))
        },
        programs: Arc::new(Shell {
            fakes: fakes.to_vec(),
            env: env.clone(),
            ..Shell::default()
        }),
        out: &|line| out.borrow_mut().extend([line, "\n"]),
        err: &|line| err.borrow_mut().extend([line, "\n"]),
    };
    let code = gatekeeper::run(&args, &caller);
    let text = out.borrow().clone() + &err.borrow();
    (i32::from(code), text)
}

/// Starts the built program over the folder's own git: what only a real run shows.
pub fn real_gk(root: &Path, args: &[&str], env: &[(&str, &str)]) -> (i32, String) {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_gatekeeper"));
    cmd.args(args).current_dir(root);
    cmd.env("XDG_CACHE_HOME", root.join("cache"));
    cmd.env_remove("GATEKEEPER_JOB_START");
    let out = cmd.envs(env.iter().copied()).output().expect("runs");
    let text = String::from_utf8_lossy(&out.stdout) + String::from_utf8_lossy(&out.stderr);
    (out.status.code().expect("exit code"), text.into_owned())
}

pub fn sha256(path: &Path) -> String {
    gatekeeper_engine::fetch::sha256_hex(&fs::read(path).expect("read"))
}

pub const BAD: &str =
    "about = \"fails\"\nfix = \"make it pass\"\nbudget_secs = 5\nrun = \"echo boom; exit 3\"\n";
pub const DB: &str = "about = \"needs a database\"\nfix = \"none\"\nbudget_secs = 5\nneeds = [\"containers\"]\nrun = \"true\"\n";
pub const TS: &str = "\n[ts]\nprojects = [\".\"]\ninstall = \"true\"\n";
pub const OK: &str = "about = \"passes\"\nfix = \"none\"\nbudget_secs = 5\nrun = \"true\"\n";

pub fn three(name: &str) -> Root {
    repo(name, CONFIG, &[("a-bad", BAD), ("b-db", DB), ("c-ok", OK)])
}

pub fn report(root: &Path) -> serde_json::Value {
    let text = fs::read_to_string(root.join("target/gatekeeper/report.json")).expect("report");
    serde_json::from_str(&text).expect("json")
}

pub fn binary_now_secs(root: &Root) -> u64 {
    let epoch = [("GATEKEEPER_JOB_START", "0")];
    assert_eq!(gk(root, &["check", "--gate", "local/c-ok"], &epoch).0, 0);
    report(root)["jobs"][0]["setup"].as_u64().expect("setup") / 1000
}
