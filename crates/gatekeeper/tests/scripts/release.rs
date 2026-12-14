use std::fs;
use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const API: &str = "https://gitlab.example/api/v4/projects/7";
const CURL: &str = r#"#!/bin/sh
printf '%s\n' "$*" >> "$T/curl.log"
up= url= link=
while [ $# -gt 0 ]; do
  case "$1" in
  --upload-file) up=$2; shift ;;
  --data-urlencode) case "$2" in url=*) link=${2#url=} ;; esac; shift ;;
  -o | -H | -w) shift ;;
  http*) url=$1 ;;
  esac
  shift
done
key=$(printf %s "${url#https://gitlab.example/api/v4/projects/7/}" | tr / _)
case "$url" in
*/packages/generic/*)
  if [ -n "$up" ]; then cp "$up" "$T/registry/$key"; echo "$key" >> "$T/uploads"; exit 0; fi
  [ -f "$T/registry/$key" ] || exit 22 ;;
*/assets/links) echo "$link" >> "$T/links" ;;
*/releases/*)
  if [ -f "$T/release" ]; then
    printf '{"assets":{"links":['; [ ! -f "$T/links" ] || sed 's/.*/{"url":"&"},/' "$T/links"; printf ']}}\n200'
  else
    printf '{"message":"404 Not Found"}\n404'
  fi ;;
esac
"#;
const RELEASE_CLI: &str = "#!/bin/sh\nprintf '%s\\n' \"$@\" >> \"$T/release-cli.log\"\n\
                           [ ! -f \"$T/release\" ] || { echo exists >&2; exit 1; }\ntouch \"$T/release\"\n";
const SLEEP: &str = "#!/bin/sh\necho \"$1\" >> \"$T/sleep.log\"\n";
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
    for dir in ["bin", "registry", "home"] {
        fs::create_dir_all(t.join(dir)).expect("dir");
    }
    script(&t.join("bin/curl"), CURL);
    script(&t.join("bin/release-cli"), RELEASE_CLI);
    script(&t.join("bin/sleep"), SLEEP);
    t
}

fn job(t: &Path, envs: &[(&str, &str)], args: &[&str]) -> Output {
    let path = format!(
        "{}:{}",
        t.join("bin").display(),
        std::env::var("PATH").unwrap_or_default()
    );
    Command::new("sh")
        .arg(repo().join("scripts/gitlab-release.sh"))
        .args(args)
        .current_dir(repo())
        .env_remove("CI_COMMIT_TAG")
        .env_remove("RELEASE_TAG")
        .env("PATH", path)
        .env("T", t)
        .env("HOME", t.join("home"))
        .env("CI_JOB_TOKEN", "job-token")
        .env("CI_API_V4_URL", "https://gitlab.example/api/v4")
        .env("CI_PROJECT_ID", "7")
        .envs(envs.iter().copied())
        .output()
        .expect("job runs")
}

fn read(path: &Path) -> String {
    fs::read_to_string(path).unwrap_or_default()
}

fn stage(t: &Path, tag: &str) -> PathBuf {
    let d = t.join("home/forge/releases/gatekeeper").join(tag);
    fs::create_dir_all(&d).expect("forge");
    for f in FILES {
        fs::write(d.join(f), format!("{f} bytes\n")).expect("file");
    }
    d
}

#[test]
fn the_release_job_fails_naming_the_path_when_the_signed_files_never_appear() {
    let t = scratch("gitlab-release-timeout");
    let out = job(&t, &[("RELEASE_TAG", "v1.11.0")], &[]);
    let err = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(1), "{err}");
    let sig = t.join("home/forge/releases/gatekeeper/v1.11.0/SHA256SUMS.minisig");
    assert!(
        err.contains(&format!("{} did not appear within 30 min", sig.display())),
        "{err}"
    );
    assert_eq!(read(&t.join("sleep.log")), "30\n".repeat(60));
    assert!(!t.join("curl.log").exists() && !t.join("release-cli.log").exists());
}

#[test]
fn the_release_job_uploads_every_file_unchanged_with_the_job_token_and_a_rerun_adds_nothing() {
    let t = scratch("gitlab-release-ok");
    let d = stage(&t, "v1.11.0");
    let out = job(&t, &[("RELEASE_TAG", "v1.11.0")], &[]);
    assert!(out.status.success(), "{out:?}");
    let base = format!("{API}/packages/generic/gatekeeper/1.11.0");
    for f in FILES {
        let key = format!("packages_generic_gatekeeper_1.11.0_{f}");
        assert_eq!(
            fs::read(t.join("registry").join(&key)).expect("uploaded"),
            fs::read(d.join(f)).expect("staged"),
            "{f}"
        );
    }
    let links: Vec<String> = FILES.iter().map(|f| format!("{base}/{f}")).collect();
    assert_eq!(read(&t.join("links")), format!("{}\n", links.join("\n")));
    let cli = read(&t.join("release-cli.log"));
    assert!(
        cli.starts_with("create\n--tag-name\nv1.11.0\n--name\ngatekeeper v1.11.0\n"),
        "{cli}"
    );
    assert!(cli.contains("# Upgrading to v1.11.0"), "{cli}");
    let curl = read(&t.join("curl.log"));
    assert!(
        curl.lines().all(|l| l.contains("-H JOB-TOKEN: job-token")),
        "{curl}"
    );
    assert!(!curl.contains("PRIVATE-TOKEN"), "{curl}");

    let (uploads, cli) = (read(&t.join("uploads")), read(&t.join("release-cli.log")));
    fs::write(d.join("SHA256SUMS"), "a replaced list\n").expect("edit");
    let again = job(&t, &[("RELEASE_TAG", "v1.11.0")], &[]);
    assert!(again.status.success(), "{again:?}");
    let said = String::from_utf8_lossy(&again.stdout);
    assert!(
        said.contains("gatekeeper 1.11.0: SHA256SUMS published already, not replaced"),
        "{said}"
    );
    assert_eq!(read(&t.join("uploads")), uploads);
    assert_eq!(read(&t.join("release-cli.log")), cli);
    assert_eq!(read(&t.join("links")), format!("{}\n", links.join("\n")));
    assert_eq!(
        read(&t.join("registry/packages_generic_gatekeeper_1.11.0_SHA256SUMS")),
        "SHA256SUMS bytes\n"
    );
}

#[test]
fn the_release_job_publishes_an_already_pushed_tag_named_by_release_tag() {
    let t = scratch("gitlab-release-by-hand");
    stage(&t, "v1.11.0");
    let out = job(&t, &[("RELEASE_TAG", "v1.11.0")], &[]);
    assert!(out.status.success(), "{out:?}");
    assert_eq!(read(&t.join("uploads")).lines().count(), FILES.len());
    assert!(read(&t.join("release-cli.log")).contains("--tag-name\nv1.11.0\n"));
    let none = job(&scratch("gitlab-release-no-tag"), &[], &[]);
    assert_eq!(none.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&none.stderr).contains("no v tag"));
    let pushed = job(
        &scratch("gitlab-release-tag-push"),
        &[("CI_COMMIT_TAG", "v1.11.0")],
        &[],
    );
    assert_eq!(pushed.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&pushed.stderr).contains("no v tag"));
}

#[test]
fn the_tools_job_uploads_each_fully_staged_tool_with_the_job_token() {
    let t = scratch("gitlab-release-tools");
    let tools = t.join("home/forge/releases/gatekeeper/tools");
    let done = tools.join("tool-x-1.0-abc");
    let partial = tools.join("tool-y-2.0-def");
    for d in [&done, &partial] {
        fs::create_dir_all(d).expect("dir");
        fs::write(d.join("x.tar.gz"), "tar").expect("tar");
    }
    fs::write(done.join("SHA256SUMS"), "sum  x.tar.gz\n").expect("sums");
    let out = job(&t, &[], &["tools"]);
    assert!(out.status.success(), "{out:?}");
    assert_eq!(
        read(&t.join("uploads")),
        "packages_generic_tool-x-1.0-abc_1_SHA256SUMS\npackages_generic_tool-x-1.0-abc_1_x.tar.gz\n"
    );
    assert!(!read(&t.join("curl.log")).contains("PRIVATE-TOKEN"));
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
