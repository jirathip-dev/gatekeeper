use std::fs;
use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const LINUX: &str = "gatekeeper-x86_64-unknown-linux-gnu";

const FILES: [&str; 5] = [
    "SHA256SUMS",
    "SHA256SUMS.minisig",
    "gatekeeper-aarch64-apple-darwin",
    LINUX,
    "run",
];

const GH: &str = r#"#!/bin/sh
echo "gh $*" >> "$T/gh.log"
case "$1 $2" in
"workflow run") echo 42 >> "$T/runs" ;;
"run list") cat "$T/runs" 2>/dev/null || true ;;
"run watch") exit "${WATCH:-0}" ;;
"run download") echo linux built > "$9/gatekeeper-x86_64-unknown-linux-gnu" ;;
esac
"#;

const MINISIGN: &str = r#"#!/bin/sh
printf 'untrusted comment: x\nsig\ntrusted comment: %s\nsig\n' "$7" > "$5.minisig"
"#;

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
    release_locally(t, r, "stage", &[])
}

fn release_locally(t: &Path, r: &Path, verb: &str, env: &[(&str, &str)]) -> Output {
    script(&t.join("bin/gh"), GH);
    script(&t.join("bin/minisign"), MINISIGN);
    let path = format!(
        "{}:{}",
        t.join("bin").display(),
        std::env::var("PATH").unwrap_or_default()
    );
    Command::new("sh")
        .args([r.join("scripts/release.sh").to_str().expect("path"), verb])
        .env_remove("RELEASE_SIGNING_KEY")
        .envs(env.iter().copied())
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

fn head(r: &Path) -> String {
    let out = Command::new("git")
        .args(["rev-parse", "HEAD"])
        .current_dir(r)
        .output()
        .expect("git");
    String::from_utf8_lossy(&out.stdout).trim().to_owned()
}

#[test]
fn bug_363_a_release_without_its_linux_binary_is_neither_signed_nor_staged_and_says_why() {
    let t = scratch("release-no-linux");
    let r = local_repo(&t, true);
    fs::remove_file(r.join("dist").join(LINUX)).expect("rm");
    for verb in ["sign", "stage"] {
        let out = release_locally(&t, &r, verb, &[]);
        assert!(!out.status.success(), "{verb}: {out:?}");
        let err = String::from_utf8_lossy(&out.stderr);
        assert!(
            err.contains(&format!(
                "v1.11.0: dist has no {LINUX}, so nothing is signed or staged"
            )),
            "{verb}: {err}"
        );
    }
    assert_eq!(read(&r.join("dist/SHA256SUMS")), "SHA256SUMS signed\n");
    assert_eq!(read(&t.join("farrier.log")), "");
    assert!(!t.join("home/forge/releases/gatekeeper/v1.11.0").exists());
}

#[test]
fn the_linux_step_fetches_the_binary_the_mirror_built_at_the_commit() {
    let t = scratch("release-linux");
    let r = local_repo(&t, true);
    fs::remove_file(r.join("dist").join(LINUX)).expect("rm");
    let out = release_locally(&t, &r, "linux", &[]);
    assert!(out.status.success(), "{out:?}");
    let bin = r.join("dist").join(LINUX);
    assert_eq!(read(&bin), "linux built\n");
    let mode = fs::metadata(&bin).expect("bin").permissions().mode();
    assert_eq!(mode & 0o777, 0o755);
    let gh = read(&t.join("gh.log"));
    let dispatch = format!(
        "gh workflow run linux.yml --repo jirathip-dev/gatekeeper --ref main -f sha={}",
        head(&r)
    );
    assert!(gh.contains(&dispatch), "{gh}");
}

#[test]
fn a_failed_linux_build_leaves_no_binary_and_names_its_run() {
    let t = scratch("release-linux-red");
    let r = local_repo(&t, true);
    fs::remove_file(r.join("dist").join(LINUX)).expect("rm");
    let out = release_locally(&t, &r, "linux", &[("WATCH", "1")]);
    assert!(!out.status.success(), "{out:?}");
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(
        err.contains("failed: https://github.com/jirathip-dev/gatekeeper/actions/runs/42"),
        "{err}"
    );
    assert!(!r.join("dist").join(LINUX).exists());
}

#[test]
fn mend_adds_the_linux_binary_to_a_staged_release_missing_it_and_signs_its_sums_again() {
    let t = scratch("release-mend");
    let r = local_repo(&t, true);
    let forge = t.join("home/forge/releases/gatekeeper");
    let sha = "e084ea741129edc3d582108f06bfe2ca29308617";
    let mac = "gatekeeper-aarch64-apple-darwin";
    for (tag, files) in [
        ("v1.12.0", &FILES[..]),
        ("v1.13.0", &["SHA256SUMS", mac, "run"][..]),
    ] {
        fs::create_dir_all(forge.join(tag)).expect("forge");
        for f in files {
            fs::write(forge.join(tag).join(f), format!("{tag} {f}\n")).expect("file");
        }
        let sig = format!(
            "untrusted comment: x\nsig\ntrusted comment: jirathip-dev/gatekeeper {tag} {sha}\nsig\n"
        );
        fs::write(forge.join(tag).join("SHA256SUMS.minisig"), sig).expect("sig");
    }
    let out = release_locally(&t, &r, "mend", &[("RELEASE_SIGNING_KEY", "key")]);
    assert!(out.status.success(), "{out:?}");
    let d = forge.join("v1.13.0");
    assert_eq!(read(&d.join(LINUX)), "linux built\n");
    assert_eq!(read(&d.join(mac)), format!("v1.13.0 {mac}\n"));
    let sums = read(&d.join("SHA256SUMS"));
    let names: Vec<&str> = sums
        .lines()
        .filter_map(|l| l.split_whitespace().nth(1))
        .collect();
    assert_eq!(names, [mac, LINUX, "run"]);
    let signed = format!("trusted comment: jirathip-dev/gatekeeper v1.13.0 {sha}\n");
    assert!(read(&d.join("SHA256SUMS.minisig")).contains(&signed));
    let gh = read(&t.join("gh.log"));
    assert!(gh.contains(&format!("-f sha={sha}")), "{gh}");
    let upload = format!(
        "gh release upload v1.13.0 --repo jirathip-dev/gatekeeper --clobber dist/{LINUX} \
         dist/SHA256SUMS dist/SHA256SUMS.minisig"
    );
    assert!(gh.contains(&upload), "{gh}");
    assert!(!gh.contains("v1.12.0"), "{gh}");
    assert_eq!(
        read(&forge.join("v1.12.0/SHA256SUMS")),
        "v1.12.0 SHA256SUMS\n"
    );
    assert_eq!(read(&t.join("farrier.log")), "verify\n");
}
