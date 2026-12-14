#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
root=$(pwd -P)
repo=jirathip-dev/gatekeeper
download=https://github.com/$repo/releases/download
gitlab="https://gitlab.com/api/v4/projects/guyjrt%2Fgatekeeper/packages/generic https://gitlab.com/api/v4/projects/guyjrt%2Fgatekeeper-releases/packages/generic"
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

assets() {
  "$py" -c 'import sys, tomllib
for a in tomllib.load(open(sys.argv[1], "rb")).get("asset", {}).values():
    print(a["url"], a["sha256"])' "$1"
}

pinned() { assets "$path" | grep -q "^$download/$tag/"; }

published() { curl -fsSL -o /dev/null "$download/$tag/SHA256SUMS" < /dev/null 2> /dev/null; }

put() {
  mkdir -p "$out"
  cp "$1"/*.tar.gz "$out/"
  cp "$1/SHA256SUMS" "$out/.SHA256SUMS.part"
  mv "$out/.SHA256SUMS.part" "$out/SHA256SUMS"
  echo "$tag: staged in $out"
}

copy() {
  mkdir -p "$dir/$tag/copy"
  assets "$path" > "$dir/$tag/assets"
  while read -r url sum; do
    file=${url#"$download/$tag/"}
    [ "$file" != "$url" ] || { echo "$tag: $url is not in its release, not copied" >&2; return 1; }
    for p in $gitlab; do
      curl -fsSL -o "$dir/$tag/copy/$file" "$p/$tag/1/$file" < /dev/null 2> /dev/null && break
    done
    got=$(shasum -a 256 "$dir/$tag/copy/$file" 2> /dev/null | cut -d' ' -f1)
    [ "$got" = "$sum" ] || { echo "$tag: $file sha256 '$got' is not the pinned $sum, not copied" >&2; return 1; }
  done < "$dir/$tag/assets"
  (cd "$dir/$tag/copy" && shasum -a 256 -- *.tar.gz > SHA256SUMS)
  put "$dir/$tag/copy"
}

built() {
  read -r name version bin < "dist/$tag/meta"
  (cd "dist/$tag" && shasum -a 256 -- *.tar.gz > SHA256SUMS && cat SHA256SUMS)
  put "dist/$tag"
  while read -r sum file; do
    target=${file#"$name-$version-"}
    echo "pin for $name.toml:"
    printf '[asset.%s]\nurl = "%s"\nsha256 = "%s"\nbin = "%s"\n' "${target%.tar.gz}" "$download/$tag/$file" "$sum" "$bin"
  done < "dist/$tag/SHA256SUMS"
}

case "${1:-}" in
build)
  rm -rf dist && mkdir -p dist
  plan > "$dir/plan"
  while IFS="$(printf '\t')" read -r tag name version path bin targets; do
    if pinned || published; then echo "$tag: published already, not rebuilt"; continue; fi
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
  plan > "$dir/plan"
  while IFS="$(printf '\t')" read -r tag name version path bin targets <&3; do
    if published; then echo "$tag: published already, never replaced"; continue; fi
    out=$forge/$tag
    if [ -f "$out/SHA256SUMS" ]; then
      echo "$tag: staged already in $out"
    elif [ -f "dist/$tag/meta" ]; then
      built
    elif pinned; then
      copy || exit 1
    else
      continue
    fi
    gh release create "$tag" --repo "$repo" --title "$tag" --notes "gatekeeper tool $name $version ($path)" \
      --latest=false "$out"/*.tar.gz "$out/SHA256SUMS" < /dev/null
    echo "$tag: published at $download/$tag/"
  done 3< "$dir/plan"
  ;;
*)
  echo "usage: scripts/tools.sh build|stage" >&2
  exit 2
  ;;
esac
