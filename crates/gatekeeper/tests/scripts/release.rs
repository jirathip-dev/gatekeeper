use std::fs;
use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const FILES: [&str; 4] = [
    "SHA256SUMS",
    "SHA256SUMS.minisig",
    "gatekeeper-aarch64-apple-darwin",
    "run",
];

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn script(path: &Path, text: &str) {
    fs::write(path, text).expect("script");
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).expect("chmod");
}

fn scratch(name: &str) -> PathBuf {
    let t = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    if t.exists() {
        fs::remove_dir_all(&t).expect("clean");
    }
    for dir in ["bin", "home"] {
        fs::create_dir_all(t.join(dir)).expect("dir");
    }
    t
}

fn read(path: &Path) -> String {
    fs::read_to_string(path).unwrap_or_default()
}

fn local_repo(t: &Path, verified: bool) -> PathBuf {
    let r = t.join("repo");
    fs::create_dir_all(r.join("scripts")).expect("scripts");
    fs::create_dir_all(r.join("dist")).expect("dist");
    fs::copy(
        repo().join("scripts/release.sh"),
        r.join("scripts/release.sh"),
    )
    .expect("copy");
    fs::write(
        r.join("Cargo.toml"),
        "[workspace.package]\nversion = \"1.11.0\"\n",
    )
    .expect("cargo");
    for f in FILES {
        fs::write(r.join("dist").join(f), format!("{f} signed\n")).expect("dist");
    }
    let farrier = if verified { "exit 0" } else { "exit 1" };
    script(
        &t.join("bin/cargo"),
        &format!(
            "#!/bin/sh\nwhile [ \"$1\" != --root ]; do shift; done\nmkdir -p \"$2/bin\"\n\
             printf '#!/bin/sh\\necho verify >> \"$T/farrier.log\"\\n{farrier}\\n' > \"$2/bin/farrier\"\n\
             chmod +x \"$2/bin/farrier\"\n"
        ),
    );
    for args in [
        &["init", "-q"][..],
        &["add", "."],
        &["-c", "commit.gpgsign=false", "commit", "-qm", "x"],
    ] {
        let ok = Command::new("git")
            .args(args)
            .current_dir(&r)
            .env("GIT_AUTHOR_NAME", "t")
            .env("GIT_AUTHOR_EMAIL", "t@t")
            .env("GIT_COMMITTER_NAME", "t")
            .env("GIT_COMMITTER_EMAIL", "t@t")
            .status()
            .expect("git");
        assert!(ok.success());
    }
    r
}

fn stage_locally(t: &Path, r: &Path) -> Output {
    let path = format!(
        "{}:{}",
        t.join("bin").display(),
        std::env::var("PATH").unwrap_or_default()
    );
    Command::new("sh")
        .args([
            r.join("scripts/release.sh").to_str().expect("path"),
            "stage",
        ])
        .env("PATH", path)
        .env("T", t)
        .env("HOME", t.join("home"))
        .output()
        .expect("stage runs")
}

#[test]
fn the_local_stage_step_verifies_then_puts_the_signed_files_in_the_forge_folder() {
    let t = scratch("release-stage");
    let r = local_repo(&t, true);
    let out = stage_locally(&t, &r);
    assert!(out.status.success(), "{out:?}");
    assert_eq!(read(&t.join("farrier.log")), "verify\n");
    let d = t.join("home/forge/releases/gatekeeper/v1.11.0");
    let mut staged: Vec<String> = fs::read_dir(&d)
        .expect("forge")
        .map(|e| e.expect("entry").file_name().to_string_lossy().into_owned())
        .collect();
    staged.sort();
    assert_eq!(staged, FILES);
    for f in FILES {
        assert_eq!(read(&d.join(f)), format!("{f} signed\n"));
    }
    let again = stage_locally(&t, &r);
    assert!(
        String::from_utf8_lossy(&again.stdout).contains("v1.11.0: staged already"),
        "{again:?}"
    );
}

#[test]
fn the_local_stage_step_stages_nothing_when_the_minisign_check_fails() {
    let t = scratch("release-stage-refused");
    let r = local_repo(&t, false);
    let out = stage_locally(&t, &r);
    assert!(!out.status.success(), "{out:?}");
    assert_eq!(read(&t.join("farrier.log")), "verify\n");
    assert!(!t.join("home/forge/releases/gatekeeper/v1.11.0").exists());
}
