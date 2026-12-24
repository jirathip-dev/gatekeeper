use gatekeeper_engine::fetch::{
    Asset, BinaryTool, NodeTool, Package, ToolFile, asset_path, node_path, sha256_hex,
};
use gatekeeper_engine::selftest::each;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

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
    let err = asset_path(&asset, None, &cache).expect_err("a wrong checksum must be refused");
    assert!(err.0.contains("refused"), "{err}");
    assert!(
        !cache
            .join("tools")
            .join("0".repeat(64))
            .join("tool")
            .exists()
    );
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
    let got = asset_path(&asset, None, &cache).expect("fetched");
    assert_eq!(fs::read(&got).expect("cached"), bytes);
    fs::remove_file(&file).expect("drop the source");
    assert_eq!(
        asset_path(&asset, None, &cache).expect("served from the cache"),
        got
    );
}

#[test]
fn four_threads_that_fetch_one_tool_at_once_all_get_it() {
    let dir = scratch("fetch-at-once");
    let (url, sha256) = tarball(&dir, "tool", "#!/bin/sh\necho tool\n");
    let asset = Asset {
        url,
        sha256,
        bin: Some("package/bin/run.js".into()),
    };
    let caches: Vec<PathBuf> = (0..5)
        .flat_map(|round| std::iter::repeat_n(dir.join(format!("cache-{round}")), 4))
        .collect();
    let got = each(&caches, |cache| asset_path(&asset, None, cache));
    for path in got {
        assert!(path.expect("fetched").is_file());
    }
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
    let (url, sha256) = tarball(&dir, "tool", "#!/bin/sh\necho tool\n");
    let (other, other_sha) = tarball(&dir, "other", "elsewhere\n");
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
    let bin = node_path(&tool, "this-target", &cache).expect("fetched");
    let out = Command::new(&bin).output().expect("the bin runs");
    assert_eq!(String::from_utf8_lossy(&out.stdout), "tool\n");
    let modules = bin.ancestors().nth(3).expect("node_modules");
    assert!(!modules.join("@scope").exists());
    assert_eq!(
        node_path(&tool, "this-target", &cache).expect("cached"),
        bin
    );
}

#[test]
fn an_npm_tarball_whose_sha256_differs_is_refused_and_nothing_is_installed() {
    let dir = scratch("fetch-node-wrong");
    let (url, _) = tarball(&dir, "tool", "#!/bin/sh\necho tool\n");
    let tool = node_tool(vec![Package {
        name: "tool".into(),
        url,
        sha256: "0".repeat(64),
        target: None,
    }]);
    let cache = dir.join("cache");
    let err =
        node_path(&tool, "this-target", &cache).expect_err("a wrong checksum must be refused");
    assert!(err.0.contains("refused"), "{err}");
    let installed = fs::read_dir(cache.join("tools"))
        .expect("tools dir")
        .filter_map(Result::ok)
        .any(|e| e.path().join("node_modules/tool/bin/run.js").exists());
    assert!(!installed);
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
    let err = asset_path(&wrong, None, &cache).expect_err("a wrong checksum must be refused");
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
    let bin = asset_path(&right, None, &cache).expect("fetched");
    let out = Command::new(&bin).output().expect("the bin runs");
    assert_eq!(String::from_utf8_lossy(&out.stdout), "built\n");
}

#[test]
fn bug_380_a_failed_setup_caches_nothing_and_the_next_fetch_runs_setup_again() {
    let dir = scratch("fetch-setup-retry");
    let (url, bytes) = built_archive(&dir);
    let cache = dir.join("cache");
    let asset = Asset {
        url,
        sha256: sha256_hex(&bytes),
        bin: Some("bin/sqlx".into()),
    };
    let fixed = dir.join("fixed");
    let setup = format!("cp '{}' bin/sqlx", fixed.display());
    asset_path(&asset, Some(&setup), &cache).expect_err("setup fails while its input is missing");
    assert!(!cache.join("tools").join(&asset.sha256).exists());
    fs::write(&fixed, "#!/bin/sh\necho set up\n").expect("setup input");
    let bin = asset_path(&asset, Some(&setup), &cache).expect("setup runs again");
    let out = Command::new(&bin).output().expect("the bin runs");
    assert_eq!(String::from_utf8_lossy(&out.stdout), "set up\n");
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
