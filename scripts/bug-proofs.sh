#!/bin/sh
set -eu
export LC_ALL=C
cd "$(dirname "$0")/.."
red=0

say() {
  echo "$*"
  red=1
}

found() {
  grep -roE '^ *fn bug_[0-9]+_' crates --include='*.rs' | sed -E 's/^(.*): *fn bug_([0-9]+)_$/\2 \1/' | sort
}

patches() {
  for p in ci/bugs/*.patch; do
    [ ! -f "$p" ] || basename "$p" .patch
  done | sort -n
}

within() {
  crate=crates/$2
  case "$3" in
  --lib) case "$4" in "$crate"/src/*) return 0 ;; esac ;;
  --test) case "$5" in "$crate/tests/$4.rs" | "$crate/tests/$4"/*) return 0 ;; esac ;;
  esac
  return 1
}

links() {
  found > "$tmp/found"
  cut -d' ' -f1 "$tmp/found" | sort -un > "$tmp/tests"
  patches > "$tmp/patches"
  for n in $(grep -vxFf "$tmp/patches" "$tmp/tests" || true); do
    say "bug_${n}_: no ci/bugs/$n.patch takes the fix of #$n out"
  done
  for n in $(grep -vxFf "$tmp/tests" "$tmp/patches" || true); do
    say "ci/bugs/$n.patch: no test is named bug_${n}_"
  done
  while read -r n; do
    p=ci/bugs/$n.patch
    git apply --check "$p" 2> /dev/null || say "$p: it does not apply: cut it again from the fix as it is now"
    target=$(sed -n 's/^Run: //p' "$p")
    if echo "$target" | grep -qE '^-p [^ ]+ (--lib|--test [^ ]+)$'; then
      for file in $(sed -n "s/^$n //p" "$tmp/found" | uniq); do
        within $target "$file" || say "$file: its bug_${n}_ test is outside \`$target\`, the target $p runs"
      done
    else
      say "$p: no \`Run: -p <crate> --lib\` or \`Run: -p <crate> --test <target>\` line"
    fi
    ! grep -qE '^\+\+\+ b/.*tests(/|\.rs)' "$p" || say "$p: it changes a test, not the fix"
  done < "$tmp/patches"
}

copy() {
  tree=$out/tree
  rm -rf "$tree"
  mkdir -p "$tree"
  git ls-files -z --cached --others --exclude-standard | tar --null -T - -cf "$out/tree.tar"
  tar -xmf "$out/tree.tar" -C "$tree"
  cd "$tree"
  git init -q
  git add -A
  git -c user.name=proof -c user.email=proof@localhost -c commit.gpgsign=false commit -qm tree
}

green() {
  for n in "$@"; do sed -n 's/^Run: //p' "ci/bugs/$n.patch"; done | sort -u > "$tmp/targets"
  while read -r target; do
    "$nextest" nextest run --locked $target -E 'test(/(^|::)bug_/)' > "$out/green.log" 2>&1 < /dev/null || {
      say "$target: bug_ tests red with every fix in, so nothing is proven: $out/green.log"
      exit 1
    }
  done < "$tmp/targets"
}

prove() {
  n=$1 p=ci/bugs/$1.patch log=$out/$1.log code=0
  target=$(sed -n 's/^Run: //p' "$p")
  want=$(grep -c "^$n " "$tmp/found")
  git apply "$p"
  "$nextest" nextest run --color never --no-fail-fast --locked $target -E "test(/(^|::)bug_${n}_/)" > "$log" 2>&1 < /dev/null || code=$?
  ran=$(grep -E '^ *Summary \[' "$log" | tail -n 1 | sed 's/^ *Summary \[[^]]*\] *//')
  case "$code" in
  100)
    case "$ran" in
    "$want test run: 0 passed, "* | "$want tests run: 0 passed, "*) echo "#$n: red without its fix" ;;
    *) say "$p: not each of the $want bug_${n}_ tests fails without its fix ($ran): $log" ;;
    esac
    ;;
  0) say "$p: the test of #$n does not fail without its fix: $log" ;;
  4) say "$p: $target runs no test named bug_${n}_: $log" ;;
  *) say "$p: it does not build without the fix (exit $code), which proves nothing: $log" ;;
  esac
  pkill -f "$out/target/" || true
  git checkout -q .
}

nextest=${NEXTEST_BIN:-cargo-nextest}
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
verb=${1:-}
[ $# -eq 0 ] || shift
case "$verb" in
links)
  links
  ;;
prove)
  links
  [ "$red" = 0 ] || exit 1
  [ $# -gt 0 ] || set -- $(cat "$tmp/patches")
  out=$PWD/target/bug-proofs
  export CARGO_TARGET_DIR="$out/target"
  copy
  green "$@"
  for n in "$@"; do prove "$n"; done
  ;;
*)
  echo "usage: scripts/bug-proofs.sh links | prove [<issue>...]" >&2
  exit 2
  ;;
esac
exit "$red"
