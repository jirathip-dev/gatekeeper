#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
root=$(pwd -P)
api=https://gitlab.com/api/v4/projects/guyjrt%2Fgatekeeper/packages/generic
forge=$HOME/forge/releases/gatekeeper/tools
host=aarch64-apple-darwin
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
for py in python3.14 python3.13 python3.12 python3.11 python3 ''; do
  [ -n "$py" ] || { echo "no python3 with tomllib (3.11+)" >&2; exit 1; }
  "$py" -c 'import tomllib' 2> /dev/null && break
done

plan() {
  "$py" - <<'EOF'
import glob, hashlib, json, os, tomllib
for path in sorted(glob.glob("packs/*/tools/*.toml")):
    with open(path, "rb") as f:
        tool = tomllib.load(f)
    if "build" not in tool:
        continue
    name = os.path.basename(path)[: -len(".toml")]
    recipe = dict(tool["build"], script=tool["build"]["script"].replace("$REPO_ROOT", "$GITHUB_WORKSPACE"))
    key = hashlib.sha256(json.dumps([tool["version"], recipe], sort_keys=True).encode()).hexdigest()[:12]
    print("\t".join([f"tool-{name}-{tool['version']}-{key}", name, tool["version"], path, tool["build"]["bin"], " ".join(tool["build"]["targets"])]))
EOF
}

published() {
  for p in "$api" https://gitlab.com/api/v4/projects/guyjrt%2Fgatekeeper-releases/packages/generic; do
    curl -fsS -o /dev/null "$p/$tag/1/SHA256SUMS" 2> /dev/null && return 0
  done
  return 1
}

case "${1:-}" in
build)
  rm -rf dist && mkdir -p dist
  plan > "$dir/plan"
  while IFS="$(printf '\t')" read -r tag name version path bin targets; do
    if published; then echo "$tag: published already, not rebuilt"; continue; fi
    for t in $targets; do [ "$t" = "$host" ] || echo "$tag: $t needs a host this fleet lacks, not built"; done
    case " $targets " in *" $host "*) ;; *) continue ;; esac
    out="$dir/$tag/out"
    mkdir -p "$out" "$dir/$tag/work" "dist/$tag"
    "$py" -c 'import sys, tomllib; print(tomllib.load(open(sys.argv[1], "rb"))["build"]["script"])' "$path" > "$dir/$tag/build.sh"
    (cd "$dir/$tag/work" && OUT="$out" VERSION="$version" REPO_ROOT="$root" bash -euo pipefail "$dir/$tag/build.sh")
    tar -czf "dist/$tag/$name-$version-$host.tar.gz" -C "$out" .
    printf '%s %s %s\n' "$name" "$version" "$bin" > "dist/$tag/meta"
  done < "$dir/plan"
  ;;
stage)
  for d in dist/tool-*/; do
    [ -d "$d" ] || { echo "no tool to stage"; exit 0; }
    tag=$(basename "$d")
    if published; then echo "$tag: published already, never replaced"; continue; fi
    out=$forge/$tag
    if [ -f "$out/SHA256SUMS" ]; then echo "$tag: staged already in $out, not replaced"; continue; fi
    read -r name version bin < "$d/meta"
    (cd "$d" && shasum -a 256 -- *.tar.gz > SHA256SUMS && cat SHA256SUMS)
    mkdir -p "$out"
    cp "$d"*.tar.gz "$out/"
    cp "$d"SHA256SUMS "$out/.SHA256SUMS.part"
    mv "$out/.SHA256SUMS.part" "$out/SHA256SUMS"
    echo "$tag: staged in $out for the GitLab tools job"
    while read -r sum file; do
      [ "$file" = SHA256SUMS ] && continue
      target=${file#"$name-$version-"}
      echo "pin for $name.toml:"
      printf '[asset.%s]\nurl = "%s"\nsha256 = "%s"\nbin = "%s"\n' "${target%.tar.gz}" "$api/$tag/1/$file" "$sum" "$bin"
    done < "$d/SHA256SUMS"
  done
  ;;
*)
  echo "usage: scripts/tools.sh build|stage" >&2
  exit 2
  ;;
esac
