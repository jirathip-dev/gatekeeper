use crate::support::{folder, write};
use std::path::Path;
use std::process::Command;

const VENDORED: &str = "\
dep||include!(concat!(env!(\"OUT_DIR\"), \"/private.rs\"));
mac|lib = { proc-macro = true }|#[proc_macro] pub fn same(t: proc_macro::TokenStream) -> proc_macro::TokenStream { t }";
const OWN: &str = "\
model|dependencies = { dep = \"1\", mac = \"1\" }|pub fn two() -> u8 { mac::same!(dep::one() + 1) }
engine|dependencies = { model = { path = \"../model\" } }|pub fn three() -> u8 { model::two() + 1 }";
const BUILD: &str = "fn main() { std::fs::write(std::env::var(\"OUT_DIR\").unwrap() + \"/private.rs\", \"#[inline] pub fn one() -> u8 { 1 }\").unwrap(); }";
const WORKSPACE: &str = "workspace = { members = [\"model\", \"engine\"], resolver = \"3\" }\nprofile.dev.package.\"*\".debug = false\n";

const TWICE: &str = "set -e
export SCCACHE_DIR=\"$T/sccache\" XDG_CACHE_HOME=\"$T/xdg\" CARGO_HOME=\"$T/home\"
socket=$(mktemp -d)
export SCCACHE_SERVER_UDS=\"$socket/s\"
trap 'sccache --stop-server >/dev/null; rm -rf \"$socket\"' EXIT
sccache --start-server >/dev/null 2>&1
for c in first second-longer; do
    cd \"$T/$c\"
    mkdir scripts .cargo
    for f in scripts/rustc.sh .cargo/config.toml; do cp \"$SOURCES/$f\" $f; done
    sccache --zero-stats >/dev/null
    \"$CARGO\" build --offline
    echo $c $(sccache --show-stats | awk '/^Cache (hits|misses)  /{print $3}') $(ls target/debug/incremental | wc -l)
done";

fn packages(root: &Path, all: &str) {
    for line in all.lines() {
        let parts: Vec<&str> = line.split('|').collect();
        let (name, toml, lib) = (parts[0], parts[1], parts[2]);
        let package = format!("name = \"{name}\", version = \"1.0.0\", edition = \"2024\"");
        let toml = format!("package = {{ {package} }}\n{toml}\n");
        write(root, &format!("{name}/Cargo.toml"), &toml);
        write(root, &format!("{name}/src/lib.rs"), lib);
        let sums = format!("{name}/.cargo-checksum.json");
        write(root, &sums, "{\"files\":{}}");
    }
}

#[test]
fn a_second_checkout_gets_every_library_from_a_real_sccache() {
    if Command::new("sccache").arg("--version").output().is_err() {
        eprintln!("skipped: this host has no sccache");
        return;
    }
    let t = folder("rustc-checkouts");
    let vendor = t.join("vendor");
    write(&vendor, "dep/build.rs", BUILD);
    packages(&vendor, VENDORED);
    let config = format!(
        "[build]\nrustc-wrapper = \"sccache\"\n[source]\ncrates-io.replace-with = \"v\"\nv.directory = {vendor:?}\n"
    );
    write(&t, "home/config.toml", &config);
    for name in ["first", "second-longer"] {
        packages(&t.join(name), OWN);
        write(&t.join(name), "Cargo.toml", WORKSPACE);
    }
    let kept = ["PATH", "HOME", "TMPDIR", "RUSTUP_HOME", "RUSTUP_TOOLCHAIN"];
    let kept = std::env::vars().filter(|(name, _)| kept.contains(&&**name));
    let mut sh = Command::new("sh");
    sh.args(["-c", TWICE]).env_clear().envs(kept);
    sh.env("T", &*t).env("SOURCES", super::rustc::repo());
    let out = sh.env("CARGO", env!("CARGO")).output().expect("sh");
    let seen = String::from_utf8_lossy(&out.stdout);
    let hits_misses_states = "first 0 3 2\nsecond-longer 3 0 2\n";
    assert_eq!(seen, hits_misses_states, "{out:?}");
}
