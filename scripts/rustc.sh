#!/bin/sh
set -eu
host=$(sed -n 's/^ *rustc-wrapper *= *"\(.*\)" *$/\1/p' "${CARGO_HOME:-$HOME/.cargo}/config.toml" 2>/dev/null | head -n 1)
[ -n "$host" ] || exec "$@"
[ "${1##*/}" = rustc ] || exec "$host" "$@"
root=$(cd "$(dirname "$0")/.." && pwd -P)
if [ -n "${OUT_DIR:-}" ]; then
    set -- "$@" "--remap-path-prefix=$root/="
    export SCCACHE_BASEDIRS="$root"
fi
prev='' name='' extra='' dir='' lib=''
for arg in "$@"; do
    case "$prev $arg" in
        "--crate-name "*) name=$arg ;;
        "--crate-type lib") lib=1 ;;
        "-C extra-filename="*) extra=${arg#*=} ;;
        "-C incremental="*) dir=${arg#*=} ;;
    esac
    prev=$arg
done
[ -n "$lib" ] && [ -n "$dir" ] && [ -n "$name" ] && [ -n "$extra" ] || exec "$host" "$@"
own=$dir/$name$extra
n=$#
while [ "$n" -gt 0 ]; do
    arg=$1
    shift
    [ "$arg" != "incremental=$dir" ] || arg=incremental=$own
    set -- "$@" "$arg"
    n=$((n - 1))
done
set -- "$@" -Zallow-features= -Zremap-cwd-prefix=.
RUSTC_BOOTSTRAP=1
export RUSTC_BOOTSTRAP
[ ! -d "$own" ] || exec "$@"
export SCCACHE_ALLOW_INCREMENTAL=cache SCCACHE_BASEDIRS="$root"
"$host" "$@"
store=${XDG_CACHE_HOME:-$HOME/.cache}/gatekeeper/incremental
shared=$store/$name$extra.tar
if [ -d "$own" ]; then
    mkdir -p "$store" && tar -cf "$shared.$$" -C "$own" . && mv -f "$shared.$$" "$shared" || rm -f "$shared.$$"
    find "$store" -type f -mtime +14 -exec rm -f {} + || :
elif [ -f "$shared" ]; then
    touch -c "$shared" || :
    mkdir -p "$own.$$" && tar -xf "$shared" -C "$own.$$" && mv "$own.$$" "$own" || rm -rf "$own.$$"
fi 2>/dev/null
