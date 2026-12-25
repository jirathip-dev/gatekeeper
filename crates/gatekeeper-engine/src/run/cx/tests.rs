use super::*;
use crate::testing::{Dir, lane};

#[test]
fn a_check_s_pack_table_is_needed_and_its_install_must_pass() {
    let dir = Dir::of("cx-packs", &[]);
    let mut cx = lane(&dir);
    let note = OnceCell::new();
    let told = |cx: &RunCtx| {
        let check = cx.check(dir.path(), &note, &[]);
        let ts = check.ts().map(|t| t.projects.clone()).map_err(|e| e.0);
        let installed = check
            .ts_installed()
            .map(|t| t.install.clone())
            .map_err(|e| e.0);
        let swift = check.swift().map(|s| s.sources.clone()).map_err(|e| e.0);
        (ts, installed, swift)
    };
    let no =
        |pack: &str| format!("the {pack} pack's checks need [{pack}] in .gatekeeper/config.toml");
    let (ts, swift) = (no("ts"), no("swift"));
    assert_eq!(told(&cx), (Err(ts.clone()), Err(ts), Err(swift)));
    let install = "echo ran > installed";
    let config = |install: &str| {
        let head = "packs = []\nintegration = \"main\"\npin = \"checkout\"\n";
        let ts = format!("[ts]\nprojects = [\"web\"]\ninstall = \"{install}\"\n");
        toml::from_str(&format!("{head}{ts}[swift]\nsources = [\"App\"]\n")).expect("config")
    };
    cx.config = config(install);
    let (web, app) = (vec!["web".to_owned()], vec!["App".to_owned()]);
    assert_eq!(
        told(&cx),
        (Ok(web.clone()), Ok(install.to_owned()), Ok(app.clone()))
    );
    assert_eq!(dir.read("installed").as_deref(), Some("ran\n"));
    cx.config = config("echo why >&2; exit 3");
    let failed = "[ts] install `echo why >&2; exit 3` failed: why".to_owned();
    assert_eq!(told(&cx), (Ok(web), Err(failed), Ok(app)));
}

#[test]
fn a_gate_command_sees_its_env_and_its_host() {
    let dir = Dir::of("cx-env", &[]);
    let mut cx = lane(&dir);
    let pair = |k: &str, v: &str| (k.to_owned(), v.to_owned());
    assert_eq!(cx.gate_env(), [pair("GATEKEEPER_HOST", "lane")]);
    cx.env = vec![pair("A", "b")];
    cx.host = Host::Ci { warm_cache: false };
    let want = [pair("A", "b"), pair("GATEKEEPER_HOST", "ci")];
    assert_eq!(cx.gate_env(), want);
    assert_eq!(cx.check(dir.path(), &OnceCell::new(), &[]).env, want);
}

#[test]
fn this_host_s_platform_and_out_folder_are_known() {
    let macos = std::env::consts::OS == "macos";
    assert_eq!(platform() == Platform::Macos, macos);
    let out = out_dir(Path::new("repo"));
    assert_eq!(out, Path::new("repo/target/gatekeeper"));
}
