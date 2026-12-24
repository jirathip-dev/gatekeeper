use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn dir(name: &str) -> PathBuf {
    let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    if root.exists() {
        fs::remove_dir_all(&root).expect("clean");
    }
    fs::create_dir_all(&root).expect("dir");
    root
}

fn gk(root: &Path, args: &[&str], env: &[(&str, &str)]) -> (i32, String) {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_gatekeeper"));
    cmd.args(args)
        .current_dir(root)
        .env("XDG_CACHE_HOME", root.join("cache"));
    let out = cmd
        .envs(env.iter().copied())
        .output()
        .expect("gatekeeper runs");
    let text = String::from_utf8_lossy(&out.stdout) + String::from_utf8_lossy(&out.stderr);
    (out.status.code().expect("exit code"), text.into_owned())
}

#[test]
fn fixture_writes_the_shared_names_case_and_nothing_else() {
    let root = dir("hygiene-fixture");
    let to = root.join("golden");
    fs::create_dir_all(&to).expect("dir");
    fs::write(to.join("stale"), "old").expect("stale");
    let args = ["fixture", "core/hygiene/shared-names", "--to", "golden"];
    let (code, out) = gk(&root, &args, &[]);
    assert_eq!(code, 0, "{out}");
    assert!(out.starts_with("wrote "), "{out}");
    let case = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../packs/core/fixtures/hygiene/shared-names");
    let mut names: Vec<String> = fs::read_dir(&to)
        .expect("golden")
        .map(|e| e.expect("entry").file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    assert_eq!(names, ["expect", "lines.md", "names"]);
    for f in &names {
        assert_eq!(
            fs::read(to.join(f)).expect("written"),
            fs::read(case.join(f)).expect("case"),
            "{f}"
        );
    }
    for bad in ["core/hygiene/nope", "core/hygiene", "core/hygiene/_base"] {
        let (code, out) = gk(&root, &["fixture", bad, "--to", "x"], &[]);
        assert_eq!(code, 2, "{bad}: {out}");
        assert!(!root.join("x").exists(), "{bad}");
    }
    fs::write(root.join("notes"), "mine").expect("file");
    let onto_a_file = ["fixture", "core/hygiene/shared-names", "--to", "notes"];
    let (code, out) = gk(&root, &onto_a_file, &[]);
    assert_eq!(code, 2, "{out}");
    let kept = fs::read_to_string(root.join("notes")).expect("kept");
    assert_eq!(kept, "mine");
}

fn git(root: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .args(["-c", "user.name=t", "-c", "user.email=t@localhost"])
        .args(["-c", "commit.gpgsign=false"])
        .args(args)
        .current_dir(root)
        .output()
        .expect("git runs");
    assert!(out.status.success(), "git {args:?}: {out:?}");
    String::from_utf8_lossy(&out.stdout).trim().to_owned()
}

fn commit(root: &Path, message: &str) -> String {
    git(root, &["commit", "-q", "--allow-empty", "-m", message]);
    git(root, &["rev-parse", "HEAD"])
}

fn hygiene(root: &Path, flags: &[&str]) -> (i32, String) {
    let args = [&["check", "--gate", "core/hygiene"][..], flags].concat();
    gk(root, &args, &[("DROVER_PRIVATE_NAMES", "acme-secret")])
}

#[test]
fn a_ci_push_run_scans_only_the_commit_messages_since_its_base() {
    let root = dir("hygiene-push");
    fs::create_dir_all(root.join(".gatekeeper")).expect("dir");
    let config = "packs = [\"core\"]\nintegration = \"staging\"\npin = \"checkout\"\n";
    fs::write(root.join(".gatekeeper/config.toml"), config).expect("config");
    fs::write(root.join(".gitignore"), "cache/\ntarget/\n").expect("ignore");
    git(&root, &["init", "-q"]);
    git(&root, &["add", "-A"]);
    let base = commit(&root, "init");
    git(&root, &["update-ref", "refs/remotes/origin/staging", &base]);
    let old = commit(&root, "release for acme-secret");
    let before = commit(&root, "clean one");
    commit(&root, "clean two");
    let old_hit = format!("private-name #1 at commit {} message", &old[..7]);
    let push = ["--ci", "--push", "staging", "--base"];
    let (code, out) = hygiene(&root, &[&push[..], &[&before]].concat());
    assert_eq!(code, 0, "clean push: {out}");
    assert!(!out.contains(&old_hit), "clean push: {out}");
    let pushed = git(&root, &["rev-parse", "HEAD"]);
    let leak = commit(&root, "leak acme-secret");
    let leak_hit = format!("private-name #1 at commit {} message", &leak[..7]);
    let (code, out) = hygiene(&root, &[&push[..], &[&pushed]].concat());
    assert_ne!(code, 0, "leaky push: {out}");
    assert!(out.contains(&leak_hit), "leaky push: {out}");
    assert!(!out.contains(&old_hit), "leaky push: {out}");
    for flags in [
        &["--ci", "--push", "staging"][..],
        &["--ci", "--pr", "7"],
        &[],
    ] {
        let (code, out) = hygiene(&root, flags);
        assert_ne!(code, 0, "{flags:?}: {out}");
        assert!(out.contains(&old_hit), "{flags:?}: {out}");
        assert!(out.contains(&leak_hit), "{flags:?}: {out}");
    }
}
