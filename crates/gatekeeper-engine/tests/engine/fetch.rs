use crate::shell::{Fake, Shell};
use gatekeeper_engine::fetch::{
    Asset, BinaryTool, NodeTool, Package, ToolFile, asset_path, node_path, sha256_hex,
};
use gatekeeper_engine::programs::{Call, Host, Programs as _};
use gatekeeper_engine::selftest::each;
use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{Read as _, Write as _};
use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::LazyLock;

const FAKES: [(&str, Fake); 2] = [("curl", curl), ("tar", tar)];

static TOOLS: LazyLock<Shell> = LazyLock::new(|| Shell {
    fakes: FAKES.to_vec(),
    ..Shell::default()
});

fn curl(args: &[String], _: &Path, _: &BTreeMap<String, String>) -> (i32, String) {
    let [flags, o, to, url] = args else {
        panic!("curl {args:?}")
    };
    assert_eq!((flags.as_str(), o.as_str()), ("-sSfL", "-o"));
    let from = url.strip_prefix("file://").expect("a file");
    fs::copy(from, to).expect("served");
    (0, String::new())
}

fn tar(args: &[String], cwd: &Path, _: &BTreeMap<String, String>) -> (i32, String) {
    let [flags, from, c, to, more @ ..] = args else {
        panic!("tar {args:?}")
    };
    assert_eq!((flags.as_str(), c.as_str()), ("-xzf", "-C"));
    let text = fs::read_to_string(cwd.join(from)).expect("archive");
    let (path, text) = text.split_once('\n').expect("packed");
    let path = match more {
        [] => path,
        [strip] if strip == "--strip-components=1" => path.split_once('/').expect("a folder").1,
        more => panic!("tar {more:?}"),
    };
    let path = Path::new(to).join(path);
    fs::create_dir_all(path.parent().expect("parent")).expect("dir");
    fs::write(&path, text).expect("unpacked");
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).expect("chmod");
    (0, String::new())
}

fn packed(archive: &Path, path: &str, text: &str) -> (String, String) {
    fs::write(archive, format!("{path}\n{text}")).expect("archive");
    let bytes = fs::read(archive).expect("archive");
    (format!("file://{}", archive.display()), sha256_hex(&bytes))
}

fn ran(bin: &Path) -> Vec<u8> {
    let mode = fs::metadata(bin).expect("the bin").permissions().mode();
    assert_ne!(mode & 0o111, 0, "{} is executable", bin.display());
    let out = TOOLS.output(&Call {
        program: &bin.to_string_lossy(),
        args: &[],
        cwd: Path::new("."),
        env: &[],
        group: false,
    });
    out.expect("the bin runs").stdout
}

fn scratch(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    if dir.exists() {
        fs::remove_dir_all(&dir).expect("clean scratch");
    }
    fs::create_dir_all(&dir).expect("scratch");
    dir
}

#[test]
fn a_download_whose_sha256_differs_from_the_pin_is_refused_and_not_cached() {
    let dir = scratch("fetch-wrong");
    let file = dir.join("tool");
    fs::write(&file, b"#!/bin/sh\necho tool\n").expect("tool");
    let asset = Asset {
        url: format!("file://{}", file.display()),
        sha256: "0".repeat(64),
        bin: None,
    };
    let cache = dir.join("cache");
    let err =
        asset_path(&asset, None, (&cache, &*TOOLS)).expect_err("a wrong checksum must be refused");
    assert!(err.0.contains("refused"), "{err}");
    assert_eq!(in_tools(&cache), Vec::<String>::new());
}

#[test]
fn a_download_with_the_pinned_sha256_is_cached_and_runnable() {
    let dir = scratch("fetch-right");
    let file = dir.join("tool");
    let bytes = b"#!/bin/sh\necho tool\n";
    fs::write(&file, bytes).expect("tool");
    let asset = Asset {
        url: format!("file://{}", file.display()),
        sha256: sha256_hex(bytes),
        bin: None,
    };
    let cache = dir.join("cache");
    let got = asset_path(&asset, None, (&cache, &*TOOLS)).expect("fetched");
    assert_eq!(fs::read(&got).expect("cached"), bytes);
    fs::remove_file(&file).expect("drop the source");
    assert_eq!(
        asset_path(&asset, None, (&cache, &*TOOLS)).expect("served from the cache"),
        got
    );
}

#[test]
fn four_threads_that_fetch_one_tool_at_once_all_get_it() {
    let dir = scratch("fetch-at-once");
    let (url, sha256) = packed(
        &dir.join("tool.tgz"),
        "package/bin/run.js",
        "#!/bin/sh\necho tool\n",
    );
    let asset = Asset {
        url,
        sha256,
        bin: Some("package/bin/run.js".into()),
    };
    let caches: Vec<PathBuf> = (0..5)
        .flat_map(|round| std::iter::repeat_n(dir.join(format!("cache-{round}")), 4))
        .collect();
    let got = each(&caches, |cache| asset_path(&asset, None, (cache, &*TOOLS)));
    for path in got {
        assert!(path.expect("fetched").is_file());
    }
}

fn in_tools(cache: &Path) -> Vec<String> {
    let entries = fs::read_dir(cache.join("tools")).expect("tools dir");
    entries
        .map(|e| e.expect("entry").file_name().to_string_lossy().into_owned())
        .collect()
}

const CHILD_DIR: &str = "FETCH_TEST_CHILD_DIR";

fn child_dir() -> Option<PathBuf> {
    std::env::var_os(CHILD_DIR).map(PathBuf::from)
}

fn fifo(path: &Path) {
    let made = Command::new("mkfifo").arg(path).status();
    assert!(made.expect("mkfifo runs").success());
}

fn arrivals(dir: &Path) -> File {
    let arrivals = File::options().write(true).open(dir.join("arrivals"));
    arrivals.expect("the parent's fifo")
}

fn start<const N: usize>(test: &str, dir: &Path) -> [Child; N] {
    fifo(&dir.join("arrivals"));
    let children = std::array::from_fn(|_| {
        Command::new(std::env::current_exe().expect("this test binary"))
            .args(["--exact", &format!("fetch::{test}"), "--nocapture"])
            .env(CHILD_DIR, dir)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("child starts")
    });
    let mut arrived = File::open(dir.join("arrivals")).expect("arrivals");
    arrived
        .read_exact(&mut [0; N])
        .expect("every child arrives");
    children
}

fn passed(child: Child) {
    let out = child.wait_with_output().expect("child ends");
    let said = [out.stdout, out.stderr].concat();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&said));
}

fn tarball(dir: &Path, name: &str, script: &str) -> (String, String) {
    let src = dir.join(name);
    fs::create_dir_all(src.join("package/bin")).expect("package");
    fs::write(src.join("package/bin/run.js"), script).expect("script");
    let tgz = dir.join(format!("{name}.tgz"));
    let made = Command::new("tar")
        .args([
            "-czf",
            &tgz.to_string_lossy(),
            "-C",
            &src.to_string_lossy(),
            "package",
        ])
        .status()
        .expect("tar runs");
    assert!(made.success());
    let bytes = fs::read(&tgz).expect("tgz");
    (format!("file://{}", tgz.display()), sha256_hex(&bytes))
}

fn race(test: &str, fetch: impl Fn(String, String, &Path) -> PathBuf) {
    if let Some(dir) = child_dir() {
        let tgz = dir.join("tool.tgz");
        let sha256 = sha256_hex(&fs::read(&tgz).expect("tgz"));
        let mut arrivals = arrivals(&dir);
        arrivals.write_all(b".").expect("arrive");
        std::io::stdin().read_to_end(&mut Vec::new()).expect("go");
        let url = format!("file://{}", tgz.display());
        let out = Command::new(fetch(url, sha256, &dir.join("cache"))).output();
        assert_eq!(out.expect("the bin runs").stdout, b"tool\n");
        return;
    }
    let padding = "# padding\n".repeat(100_000);
    for round in 0..3 {
        let dir = scratch(&format!("{test}-{round}"));
        tarball(
            &dir,
            "tool",
            &format!("#!/bin/sh\necho tool\nexit\n{padding}"),
        );
        let mut children = start::<4>(test, &dir);
        for child in &mut children {
            drop(child.stdin.take());
        }
        children.into_iter().for_each(passed);
        assert_eq!(in_tools(&dir.join("cache")).len(), 1);
    }
}

#[test]
fn bug_430_processes_that_fetch_one_asset_at_once_all_get_it() {
    race(
        "bug_430_processes_that_fetch_one_asset_at_once_all_get_it",
        |url, sha256, cache| {
            let bin = Some("package/bin/run.js".into());
            asset_path(&Asset { url, sha256, bin }, None, (cache, &Host)).expect("fetched")
        },
    );
}

#[test]
fn bug_430_processes_that_fetch_one_node_tool_at_once_all_get_it() {
    race(
        "bug_430_processes_that_fetch_one_node_tool_at_once_all_get_it",
        |url, sha256, cache| {
            let tool = node_tool(vec![Package {
                name: "tool".into(),
                url,
                sha256,
                target: None,
            }]);
            node_path(&tool, "this-target", (cache, &Host)).expect("fetched")
        },
    );
}

fn paused_in_setup(test: &str, meanwhile: impl FnOnce(Child, &Path, &Asset)) {
    let dir = child_dir().unwrap_or_else(|| scratch(test));
    let (cache, go) = (dir.join("cache"), dir.join("go"));
    let asset = |(url, sha256)| Asset {
        url,
        sha256,
        bin: Some("package/bin/run.js".into()),
    };
    if child_dir().is_some() {
        let _open = arrivals(&dir);
        let tgz = dir.join("tool.tgz");
        let sha256 = sha256_hex(&fs::read(&tgz).expect("tgz"));
        let setup = format!(
            "printf . > '{}'; read -r _ < '{}'",
            dir.join("arrivals").display(),
            go.display()
        );
        let asset = asset((format!("file://{}", tgz.display()), sha256));
        asset_path(&asset, Some(&setup), (&cache, &*TOOLS)).expect("fetched");
        return;
    }
    let asset = asset(packed(
        &dir.join("tool.tgz"),
        "package/bin/run.js",
        "#!/bin/sh\necho tool\n",
    ));
    fifo(&go);
    let [child] = start(test, &dir);
    meanwhile(child, &dir, &asset);
}

#[test]
fn bug_430_a_fetch_leaves_a_live_runs_work_alone_and_that_run_takes_the_finished_tool() {
    let test = "bug_430_a_fetch_leaves_a_live_runs_work_alone_and_that_run_takes_the_finished_tool";
    paused_in_setup(test, |child, dir, asset| {
        let cache = dir.join("cache");
        let bin = asset_path(asset, None, (&cache, &*TOOLS)).expect("fetched beside the live run");
        assert_eq!(in_tools(&cache).len(), 2, "{:?}", in_tools(&cache));
        fs::write(&bin, "#!/bin/sh\necho first\n").expect("mark the finished tool");
        fs::write(dir.join("go"), "go\n").expect("go");
        passed(child);
        assert_eq!(in_tools(&cache), [asset.sha256.as_str()]);
        assert_eq!(ran(&bin), b"first\n");
    });
}

#[test]
fn bug_430_work_left_by_a_killed_run_is_removed_by_the_next_fetch_of_any_tool() {
    let test = "bug_430_work_left_by_a_killed_run_is_removed_by_the_next_fetch_of_any_tool";
    paused_in_setup(test, |mut child, dir, asset| {
        let cache = dir.join("cache");
        child.kill().expect("kill");
        child.wait().expect("killed");
        assert_eq!(in_tools(&cache).len(), 1);
        let (url, sha256) = packed(
            &dir.join("other.tgz"),
            "package/bin/run.js",
            "#!/bin/sh\necho other\n",
        );
        let bin = asset.bin.clone();
        let other = Asset { url, sha256, bin };
        asset_path(&other, None, (&cache, &*TOOLS)).expect("another tool");
        assert_eq!(in_tools(&cache), [other.sha256.as_str()]);
        let bin = asset_path(asset, None, (&cache, &*TOOLS)).expect("the killed run's tool");
        assert!(bin.is_file());
        fs::write(dir.join("go"), "go\n").expect("release the orphaned setup");
    });
}

fn node_tool(packages: Vec<Package>) -> NodeTool {
    NodeTool {
        version: "1.0.0".into(),
        bin: "tool/bin/run.js".into(),
        package: packages,
    }
}

#[test]
fn npm_tarballs_with_their_pinned_sha256_make_one_node_modules_and_other_targets_are_skipped() {
    let dir = scratch("fetch-node");
    let (url, sha256) = packed(
        &dir.join("tool.tgz"),
        "package/bin/run.js",
        "#!/bin/sh\necho tool\n",
    );
    let (other, other_sha) = packed(&dir.join("other.tgz"), "package/bin/run.js", "elsewhere\n");
    let tool = node_tool(vec![
        Package {
            name: "tool".into(),
            url,
            sha256,
            target: None,
        },
        Package {
            name: "@scope/binding".into(),
            url: other,
            sha256: other_sha,
            target: Some("another-target".into()),
        },
    ]);
    let cache = dir.join("cache");
    let bin = node_path(&tool, "this-target", (&cache, &*TOOLS)).expect("fetched");
    assert_eq!(String::from_utf8_lossy(&ran(&bin)), "tool\n");
    let modules = bin.ancestors().nth(3).expect("node_modules");
    assert!(!modules.join("@scope").exists());
    assert_eq!(
        node_path(&tool, "this-target", (&cache, &*TOOLS)).expect("cached"),
        bin
    );
}

#[test]
fn an_npm_tarball_whose_sha256_differs_is_refused_and_nothing_is_installed() {
    let dir = scratch("fetch-node-wrong");
    let (url, _) = packed(
        &dir.join("tool.tgz"),
        "package/bin/run.js",
        "#!/bin/sh\necho tool\n",
    );
    let tool = node_tool(vec![Package {
        name: "tool".into(),
        url,
        sha256: "0".repeat(64),
        target: None,
    }]);
    let cache = dir.join("cache");
    let err = node_path(&tool, "this-target", (&cache, &*TOOLS))
        .expect_err("a wrong checksum must be refused");
    assert!(err.0.contains("refused"), "{err}");
    assert_eq!(in_tools(&cache), Vec::<String>::new());
}

#[test]
fn bug_380_a_failed_setup_caches_nothing_and_the_next_fetch_runs_setup_again() {
    let dir = scratch("fetch-setup-retry");
    let archive = dir.join("sqlx.tar.gz");
    let (url, sha256) = packed(&archive, "bin/sqlx", "#!/bin/sh\necho built\n");
    let cache = dir.join("cache");
    let asset = Asset {
        url,
        sha256,
        bin: Some("bin/sqlx".into()),
    };
    let fixed = dir.join("fixed");
    let setup = format!("cp '{}' bin/sqlx", fixed.display());
    asset_path(&asset, Some(&setup), (&cache, &*TOOLS))
        .expect_err("setup fails while its input is missing");
    assert_eq!(in_tools(&cache), Vec::<String>::new());
    fs::write(&fixed, "#!/bin/sh\necho set up\n").expect("setup input");
    let bin = asset_path(&asset, Some(&setup), (&cache, &*TOOLS)).expect("setup runs again");
    assert_eq!(String::from_utf8_lossy(&ran(&bin)), "set up\n");
}

fn built_tools() -> Vec<(PathBuf, BinaryTool)> {
    let packs = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packs");
    let mut built = Vec::new();
    for pack in fs::read_dir(packs).expect("packs") {
        let Ok(tools) = fs::read_dir(pack.expect("pack").path().join("tools")) else {
            continue;
        };
        for file in tools {
            let path = file.expect("tool").path();
            let text = fs::read_to_string(&path).expect("tool file");
            if let ToolFile::Binary(tool) = toml::from_str(&text).expect("tool file parses")
                && tool.build.is_some()
            {
                built.push((path, tool));
            }
        }
    }
    built
}

#[test]
fn every_pack_tool_with_a_build_recipe_pins_an_asset_for_each_build_target() {
    let unpinned: Vec<String> = built_tools()
        .iter()
        .flat_map(|(path, tool)| {
            let targets = &tool.build.as_ref().expect("built").targets;
            targets
                .iter()
                .filter(|t| !tool.asset.contains_key(*t))
                .map(|t| format!("{}: {t}", path.display()))
                .collect::<Vec<_>>()
        })
        .collect();
    assert!(unpinned.is_empty(), "no [asset.*] pin for: {unpinned:#?}");
}

#[test]
fn every_built_tool_downloads_only_from_a_github_release_of_gatekeeper() {
    let github = "https://github.com/jirathip-dev/gatekeeper/releases/download/tool-";
    let elsewhere: Vec<String> = built_tools()
        .iter()
        .flat_map(|(_, tool)| tool.asset.values().map(|a| a.url.clone()))
        .filter(|url| !url.starts_with(github))
        .collect();
    assert!(elsewhere.is_empty(), "not on GitHub: {elsewhere:#?}");
}

fn built_archive(dir: &Path) -> (String, Vec<u8>) {
    let out = dir.join("out");
    fs::create_dir_all(out.join("bin")).expect("out");
    fs::write(out.join("bin/sqlx"), "#!/bin/sh\necho built\n").expect("bin");
    let archive = dir.join("sqlx-cli-0.8.6-target.tar.gz");
    let made = Command::new("tar")
        .args([
            "-czf",
            &archive.to_string_lossy(),
            "-C",
            &out.to_string_lossy(),
            ".",
        ])
        .status()
        .expect("tar runs");
    assert!(made.success());
    (
        format!("file://{}", archive.display()),
        fs::read(&archive).expect("archive"),
    )
}

#[test]
fn a_built_tools_archive_is_fetched_by_its_pin_and_refused_with_a_wrong_checksum() {
    let dir = scratch("fetch-built");
    let (url, bytes) = built_archive(&dir);
    let cache = dir.join("cache");
    let wrong = Asset {
        url: url.clone(),
        sha256: "f".repeat(64),
        bin: Some("bin/sqlx".into()),
    };
    let err =
        asset_path(&wrong, None, (&cache, &Host)).expect_err("a wrong checksum must be refused");
    assert!(err.0.contains("refused"), "{err}");
    assert!(
        !cache
            .join("tools")
            .join("f".repeat(64))
            .join("bin/sqlx")
            .exists()
    );
    let right = Asset {
        url,
        sha256: sha256_hex(&bytes),
        bin: Some("bin/sqlx".into()),
    };
    let bin = asset_path(&right, None, (&cache, &Host)).expect("fetched");
    let out = Command::new(&bin).output().expect("the bin runs");
    assert_eq!(String::from_utf8_lossy(&out.stdout), "built\n");
}
