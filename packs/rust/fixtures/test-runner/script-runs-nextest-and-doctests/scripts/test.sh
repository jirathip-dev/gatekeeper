#!/bin/sh
set -eu
cargo nextest run --workspace
sh scripts/inner.sh
