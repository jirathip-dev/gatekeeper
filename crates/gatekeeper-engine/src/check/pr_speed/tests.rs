use super::*;

fn is_release(line: &str) -> bool {
    commands(line).any(|w| release(&w))
}

#[test]
fn a_build_word_in_the_arguments_is_not_a_release_build() {
    for line in [
        "cargo clippy --release -- -D build",
        "cargo doc --release -p test",
        "cargo bench --release run",
        "cargo --config build clippy --release",
        "cargo clean --release -p test",
        "CARGO_HOME=/tmp/cargo cargo clippy --release -- -D build",
    ] {
        assert!(!is_release(line), "{line}");
    }
}

#[test]
fn a_release_build_is_found_by_its_subcommand() {
    for line in [
        "cargo build --release",
        "env VAR=x cargo build --release",
        "CARGO_HOME=/tmp/cargo cargo build --release",
        "cargo +nightly --locked test --release",
        "cargo --config net.retry=1 -Z unstable-options run --profile release",
        "cargo --color never build --profile=release",
        "{tool:cargo-nextest} nextest run --release",
        "cargo llvm-cov nextest --release",
        "cargo hack --each-feature build --release",
        "cargo auditable build --release",
        "cargo fuzz build --release",
        "cargo xtask build --release",
        "cargo tauri build --profile release",
        "cargo leptos build --release",
        "cargo component build --release",
        "cargo pgrx test --release",
        "cargo watch -x build --release",
        "cargo $FLAGS build --release",
        "cargo \"+nightly\" build --release",
    ] {
        assert!(is_release(line), "{line}");
    }
}
