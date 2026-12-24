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

table() {
    dir=$1 list=$2 type=$3 item=$4
    printf '\npub(crate) const %s: %s = &[' "$list" "$type"
    for n in $(names "$dir"); do
        if grep -q "^pub fn $item(" "$dir/$n.rs"; then
            printf '("%s", %s::%s), ' "$(echo "$n" | tr _ -)" "$n" "$item"
        fi
    done
    printf '];\n'
}

module() {
    dir=$1 use=$2
    {
        for n in $(names "$dir"); do echo "pub mod $n;"; done
        printf '\n%s\n' "$use"
        shift 2
        while [ $# -gt 0 ]; do
            table "$dir" "$1" "$2" "$3"
            shift 3
        done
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
    '#[path = "../support/repo.rs"]
mod repo;

#[path = "../support/rng.rs"]
mod rng;

#[path = "../support/shell.rs"]
mod shell;'

tests crates/gatekeeper/tests/check \
    '#[path = "../common/mod.rs"]
mod common;

#[path = "../../../gatekeeper-engine/tests/support/ci.rs"]
mod ci;

#[path = "../../../gatekeeper-engine/tests/support/repo.rs"]
mod memory;

#[path = "../../../gatekeeper-engine/tests/support/shell.rs"]
mod shell;'

module crates/gatekeeper-engine/src/check \
    'use crate::Result;
use crate::baseline::Written;
use crate::run::CheckCx;

type Table<T> = &'"'"'static [(&'"'"'static str, fn(&CheckCx) -> Result<T>)];' \
    RUN 'Table<Vec<String>>' run \
    BASELINE 'Table<Written>' baseline

module crates/gatekeeper/src/cmd \
    'use crate::Caller;
use gatekeeper_engine::Result;

type Verb = fn(&[String], &Caller) -> Result<u8>;' \
    RUN '&[(&str, Verb)]' run

./.gatekeeper/run skill --to skill
