use crate::memory::Root;
use crate::support::{executable, folder, write};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const FAKE: &str = "#!/bin/sh\n\
    echo \"$(basename \"$0\") [${SCCACHE_ALLOW_INCREMENTAL:-}] [${SCCACHE_BASEDIRS:-}] $*\"\n\
    [ -z \"${MISS:-}\" ] || { mkdir -p \"$MISS\" && echo state > \"$MISS/s\"; }\n";
const HOST: &str = "[build]\nrustc-wrapper = \"HOST\"\n";
const ONE: &str = "--crate-name|one|-C|extra-filename=-9f";

fn hosted(name: &str, config: &str) -> Root {
    let t = folder(name);
    for bin in ["rustc", "clippy-driver", "cache"] {
        write(&t, bin, FAKE);
        executable(&t.join(bin));
    }
    let host = t.join("cache").display().to_string();
    write(&t, "home/config.toml", &config.replace("HOST", &host));
    t
}

fn compile(t: &Path, compiler: &str, args: &str, (name, value): (&str, &str)) -> String {
    let mut c = Command::new(repo().join("scripts/rustc.sh"));
    c.arg(t.join(compiler)).args(args.split('|'));
    c.env_remove("OUT_DIR").env_remove("RUSTC_BOOTSTRAP");
    c.env_remove("SCCACHE_BASEDIRS")
        .env_remove("SCCACHE_ALLOW_INCREMENTAL");
    c.env("CARGO_HOME", t.join("home")).env(name, value);
    c.env("XDG_CACHE_HOME", t.join("xdg"));
    let out = c.output().expect("rustc.sh runs");
    assert!(out.status.success(), "{out:?}");
    let text = String::from_utf8_lossy(&out.stdout);
    text.trim().replace(&*t.to_string_lossy(), "T")
}

pub fn repo() -> PathBuf {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    root.canonicalize().expect("canonical")
}

#[test]
fn a_crate_with_no_incremental_state_is_asked_of_the_cache_and_an_edited_one_is_not() {
    let t = hosted("rustc-state", HOST);
    let inc = t.join("inc");
    let lib = "--crate-name|one two|--crate-type|lib|-C|extra-filename=-9f";
    let args = format!("{lib}|-C|incremental={}|src/lib.rs", inc.display());
    let (lib, own) = (lib.replace('|', " "), "incremental=T/inc/one two-9f");
    let rest = format!("{lib} -C {own} src/lib.rs -Zallow-features= -Zremap-cwd-prefix=.");
    let asked = format!("cache [cache] [{}] T/rustc {rest}", repo().display());
    let run = || compile(&t, "rustc", &args, ("MISS", ""));
    assert_eq!(run(), asked);
    fs::create_dir_all(inc.join("one two-other")).expect("another unit's state");
    assert_eq!(run(), asked);
    fs::create_dir_all(inc.join("one two-9f")).expect("its own state");
    assert_eq!(run(), format!("rustc [] [] {rest}"));
}

#[test]
fn a_cache_hit_brings_the_state_another_checkout_published() {
    let t = hosted("rustc-shared", HOST);
    let compile_in = |checkout: &str, miss: bool| {
        let dir = t.join(checkout);
        let own = dir.join("one-9f");
        let args = format!("{ONE}|--crate-type|lib|-C|incremental={}", dir.display());
        let state = own.to_string_lossy();
        let line = compile(&t, "rustc", &args, ("MISS", if miss { &state } else { "" }));
        let state = fs::read_to_string(own.join("s")).ok();
        (line.starts_with("cache"), state)
    };
    let state = Some("state\n".to_owned());
    assert_eq!(compile_in("early", false), (true, None));
    assert_eq!(compile_in("first", true), (true, state.clone()));
    assert_eq!(compile_in("second", false), (true, state.clone()));
    assert_eq!(compile_in("second", false), (false, state));

    write(&t, "xdg/gatekeeper/incremental/one-9f.tar", "cut");
    assert_eq!(compile_in("third", false), (true, None));
    assert!(!t.join("third/one-9f").exists());
}

#[test]
fn any_other_compile_is_the_hosts_as_before_but_for_an_out_dirs_checkout() {
    let t = hosted("rustc-other", HOST);
    let (test, inc) = ("--test|-C|incremental=inc", "-C|incremental=inc");
    let one = ONE.replace('|', " ");
    for (compiler, more) in [("rustc", "-O"), ("rustc", test), ("clippy-driver", inc)] {
        let want = format!("cache [] [] T/{compiler} {one} {}", more.replace('|', " "));
        let args = format!("{ONE}|{more}");
        assert_eq!(compile(&t, compiler, &args, ("MISS", "")), want);
    }
    let root = repo().display().to_string();
    let want = format!("cache [] [{root}] T/rustc {one} --remap-path-prefix={root}/=");
    assert_eq!(compile(&t, "rustc", ONE, ("OUT_DIR", "out")), want);

    let t = hosted("rustc-plain", "[build]\n");
    let run = || compile(&t, "rustc", &format!("{ONE}|{inc}"), ("MISS", ""));
    let want = format!("rustc [] [] {one} -C incremental=inc");
    assert_eq!(run(), want);
    fs::remove_file(t.join("home/config.toml")).expect("no config");
    assert_eq!(run(), want);
}
