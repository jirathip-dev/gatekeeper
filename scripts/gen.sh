#!/bin/sh
set -eu
export LC_ALL=C
cd "$(dirname "$0")/.."

cargo update --workspace --offline --quiet

version=$(sed -n '/^\[workspace.package\]/,/^\[/s/^version = "\(.*\)"/\1/p' Cargo.toml)
zeros=0000000000000000000000000000000000000000000000000000000000000000
for case in list-grew-with-pin-moved law-changed-with-pin-moved; do
    cat > "packs/core/fixtures/ratchet/$case/.gatekeeper/config.toml" <<EOF
packs = ["core"]
integration = "main"

[pin]
version = "$version"
aarch64-apple-darwin = "$zeros"
x86_64-unknown-linux-gnu = "$zeros"
EOF
done

names() {
    for f in "$1"/*.rs; do
        n=$(basename "$f" .rs)
        [ "$n" = mod ] || echo "$n"
    done
}

module() {
    dir=$1 use=$2 sig=$3 list=$4 arm=$5 none=$6
    {
        for n in $(names "$dir"); do echo "pub mod $n;"; done
        printf '\n%s\n\npub const %s: &[&str] = &[' "$use" "$list"
        for n in $(names "$dir"); do printf '"%s", ' "$(echo "$n" | tr _ -)"; done
        printf '];\n\n%s {\n    match name {\n' "$sig"
        for n in $(names "$dir"); do
            printf "        \"%s\" => $arm,\n" "$(echo "$n" | tr _ -)" "$n"
        done
        printf '        _ => %s,\n    }\n}\n' "$none"
    } > "$dir/mod.rs"
    rustfmt --edition 2024 "$dir/mod.rs"
}

index() {
    dir=$1
    {
        for n in $(names "$dir"); do [ "$n" = lib ] || echo "mod $n;"; done
        echo
        for n in $(names "$dir"); do [ "$n" = lib ] || echo "pub use $n::*;"; done
    } > "$dir/lib.rs"
}

baselines() {
    dir=$1
    {
        printf '\npub fn baseline(name: &str, cx: &CheckCx) -> Option<Result<Written>> {\n    match name {\n'
        for n in $(names "$dir"); do
            if grep -q '^pub fn baseline(' "$dir/$n.rs"; then
                printf '        "%s" => Some(%s::baseline(cx)),\n' "$(echo "$n" | tr _ -)" "$n"
            fi
        done
        printf '        _ => None,\n    }\n}\n'
    } >> "$dir/mod.rs"
    rustfmt --edition 2024 "$dir/mod.rs"
}

tests() {
    dir=$1 shared=$2
    {
        printf '%s\n\n' "$shared"
        for n in $(names "$dir"); do [ "$n" = main ] || echo "mod $n;"; done
    } > "$dir/main.rs"
    rustfmt --edition 2024 "$dir/main.rs"
}

index crates/gatekeeper-model/src

tests crates/gatekeeper-model/tests/model ''

tests crates/gatekeeper-engine/tests/engine \
    '#[path = "../support/rng.rs"]
mod rng;'

tests crates/gatekeeper/tests/check \
    '#[path = "../common/mod.rs"]
mod common;

#[path = "../../../gatekeeper-engine/tests/support/ci.rs"]
mod ci;'

module crates/gatekeeper-engine/src/check \
    'use crate::baseline::Written;
use crate::run::CheckCx;
use crate::{Error, Result};' \
    'pub fn run(name: &str, cx: &CheckCx) -> Result<Vec<String>>' NAMES '%s::run(cx)' \
    'Err(Error(format!("no built-in check `{name}`")))'
baselines crates/gatekeeper-engine/src/check

module crates/gatekeeper/src/cmd \
    'use std::process::ExitCode;' \
    'pub fn run(name: &str, args: &[String]) -> Option<ExitCode>' VERBS 'Some(%s::run(args))' None

./.gatekeeper/run skill --to skill
