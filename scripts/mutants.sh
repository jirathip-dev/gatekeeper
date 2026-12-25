#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
cap=${MUTANTS_CAP:-3300}
parts=25
engine="affected budget cache docs_config fetch graph kept plan release_targets selftest"
edges="docs_config release_targets selftest"

day=${GATEKEEPER_TODAY:-$(date -u +%Y-%m-%d)}
week=$(python3 -c 'import datetime, sys; print(datetime.date.fromisoformat(sys.argv[1]).toordinal() // 7)' "$day")
part=${1:-$((week % parts))}
case "$part" in
0 | 1 | 2) pkg=gatekeeper-model shard=$part/3 target=model skip= files='crates/gatekeeper-model/src/**/*.rs' ;;
[3-9] | 1[0-5])
  pkg=gatekeeper-engine shard=$((part - 3))/13 target=engine skip=$engine
  files='crates/gatekeeper-engine/src/{arch,docs,health,ratchet,select}/**/*.rs'
  ;;
1[6-9] | 2[01])
  pkg=gatekeeper-engine shard=$((part - 16))/6 target=engine skip=$edges
  files='crates/gatekeeper-engine/src/{baseline.rs,fetch.rs,kept.rs,packs.rs,plan.rs,run.rs,runner.rs,scope.rs,cache/**/*.rs,graph/**/*.rs,run/**/*.rs}'
  ;;
22) pkg=gatekeeper-engine shard=0/1 target=check skip= only=pin:: files='crates/gatekeeper-engine/src/pin.rs' judge=gatekeeper ;;
2[34])
  pkg=gatekeeper-engine shard=$((part - 23))/2 target=engine skip=$engine
  only='--include-ignored --skip for_every_fixture_case --skip each_case_lists_its_closure'
  files='crates/gatekeeper-engine/src/{programs.rs,repo.rs,repo/git.rs}'
  ;;
*)
  echo "usage: scripts/mutants.sh [0-24]" >&2
  exit 2
  ;;
esac

out=target/mutants
rm -rf "$out"
mkdir -p "$out"
export CARGO_PROFILE_DEV_DEBUG=false
echo "part $part of 0-$((parts - 1)): $pkg, shard $shard"
if [ -n "${judge:-}" ]; then
  "${NEXTEST_BIN:-cargo-nextest}" nextest run -p "$pkg" -p "$judge" --locked --lib --test "$target" -- "$only"
  judge="--test-package $pkg --test-package $judge --baseline skip --timeout 300"
fi
set -- ${only:-} --skip a_timed_gate_runs_through_a_stand_in_runner
for module in $skip; do set -- "$@" --skip "$module::"; done
cargo mutants --no-config --no-shuffle --output "$out" --package "$pkg" ${judge:-} --file "$files" \
  --exclude '**/tests/proofs/**' --shard "$shard" \
  --cargo-arg=--locked --cargo-arg=--lib --cargo-arg=--test --cargo-arg="$target" -- -- "$@" &
run=$!
(
  sleep "$cap" > /dev/null 2>&1 &
  nap=$!
  trap 'kill "$nap"; exit' TERM
  wait "$nap"
  touch "$out/capped"
  kill "$run"
) &
clock=$!
code=0
wait "$run" || code=$?
kill "$clock" 2> /dev/null || true
if [ -f "$out/capped" ]; then
  echo "cap reached in $cap s: cut the parts smaller in scripts/mutants.sh"
  exit 1
fi
missed=$out/mutants.out/missed.txt
if [ "$code" = 3 ]; then
  if [ ! -f "$missed" ]; then
    echo "cargo mutants left no $missed: survivors can't be ruled out"
    exit 1
  fi
  if [ -s "$missed" ]; then
    echo "survivors, beside the mutants that timed out:"
    cat "$missed"
    exit 1
  fi
  echo "no survivor: the mutants above that timed out hang the tests"
  exit 0
fi
exit "$code"
