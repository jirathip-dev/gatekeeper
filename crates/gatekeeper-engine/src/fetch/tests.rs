use super::*;
use crate::testing::Dir;

#[test]
fn a_target_is_named_for_each_platform_with_pinned_tools() {
    let each = [
        ("x86_64", "linux", Some("x86_64-unknown-linux-gnu")),
        ("aarch64", "linux", Some("aarch64-unknown-linux-gnu")),
        ("aarch64", "macos", Some("aarch64-apple-darwin")),
        ("x86_64", "macos", None),
        ("aarch64", "windows", None),
    ];
    for (arch, os, want) in each {
        assert_eq!(target_of(arch, os), want, "{arch} {os}");
    }
    let here = target_of(std::env::consts::ARCH, std::env::consts::OS);
    assert_eq!(host_target(), here);
    assert!(here.is_some());
}

#[test]
fn a_digest_is_the_known_one() {
    let abc = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
    assert_eq!(sha256_hex(b"abc"), abc);
}

#[test]
fn a_tool_s_pin_is_its_version_and_this_platform_s_digests() {
    let target = host_target().expect("target");
    for name in ["farrier", "knip", "jscpd"] {
        let want = match parsed(name).expect("tool").0 {
            ToolFile::Binary(f) => vec![f.version, f.asset[target].sha256.clone()],
            ToolFile::Node(f) => {
                let own = |p: &&Package| p.target.as_deref().is_none_or(|t| t == target);
                let shas = f.package.iter().filter(own).map(|p| p.sha256.clone());
                [f.version].into_iter().chain(shas).collect()
            }
        };
        assert!(want.len() > 1, "{name}");
        assert_eq!(pin(name).expect("pin"), want.join(" "), "{name}");
    }
}

#[test]
fn a_run_line_names_its_tools() {
    let line = "{tool:a} x {tool:b-c} {tool:open";
    assert_eq!(named_in(line).collect::<Vec<_>>(), ["a", "b-c"]);
}

#[test]
fn a_stale_file_or_folder_is_removed_and_a_missing_one_is_fine() {
    let dir = Dir::of("fetch-remove", &[("part/a/b", ""), ("archive.tgz", "")]);
    for stale in ["part", "archive.tgz", "none"] {
        let path = dir.path().join(stale);
        fs::remove(&path).expect(stale);
        assert!(!path.exists(), "{stale}");
    }
}

#[test]
fn a_tool_already_in_the_cache_is_used_as_it_is() {
    let dir = Dir::of("fetch-tool", &[]);
    let target = host_target().expect("target");
    let ToolFile::Binary(file) = parsed("farrier").expect("tool").0 else {
        panic!("a binary tool")
    };
    let asset = &file.asset[target];
    let bin = format!(
        "tools/{}/{}",
        asset.sha256,
        asset.bin.as_deref().expect("bin")
    );
    dir.write(&bin, "#!/bin/sh\n");
    assert_eq!(
        tool("farrier", (dir.path(), &*dir.programs)).expect("cached"),
        dir.path().join(bin)
    );
    let own = [("farrier".to_owned(), "/own/farrier".into())].into();
    let mine = resolve("farrier", (dir.path(), &*dir.programs), &own).expect("own");
    assert_eq!(mine, Path::new("/own/farrier"));
}

#[test]
fn a_tool_file_says_its_version() {
    let binary = "version = \"1.2\"\n[asset]\n";
    let node = "version = \"3.4\"\nbin = \"b\"\npackage = []\n";
    for (text, want) in [(binary, "1.2"), (node, "3.4")] {
        assert_eq!(parse("t.toml", text).expect("parses").version(), want);
    }
}
