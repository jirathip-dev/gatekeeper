#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
repo=jirathip-dev/gatekeeper
farrier_git=https://github.com/jirathip-dev/farrier
farrier_rev=04d7a80c55bee4082cb6dd985b71db18d482158f
triple=aarch64-apple-darwin
linux=x86_64-unknown-linux-gnu
bin=dist/gatekeeper-$triple
forge=$HOME/forge/releases/gatekeeper
version=$(sed -n '/^\[workspace.package\]/,/^\[/s/^version = "\(.*\)"/\1/p' Cargo.toml)
tag=v$version
sha=$(git rev-parse HEAD)
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT

fail() {
  echo "release: $*" >&2
  exit 1
}

need_linux() {
  [ -f "dist/gatekeeper-$linux" ] ||
    fail "$tag: dist has no gatekeeper-$linux, so nothing is signed or staged: a release ships its linux binary (scripts/release.sh linux builds it on the GitHub mirror)"
}

fetch_linux() {
  waited=0
  until gh api "repos/$repo/commits/$sha" > /dev/null 2>&1 < /dev/null; do
    [ "$waited" -lt 1800 ] || fail "$tag: $sha is not on the GitHub mirror after 30 min, so its linux binary was not built"
    sleep 30
    waited=$((waited + 30))
  done
  before=$(runs) || fail "$tag: listing the linux builds on the GitHub mirror failed"
  gh workflow run linux.yml --repo "$repo" --ref main -f sha="$sha" < /dev/null
  tries=0
  while :; do
    id=$(runs | grep -vxF "${before:-none}" | head -n 1)
    [ -z "$id" ] || break
    [ "$tries" -lt 40 ] || fail "$tag: the linux build of $sha did not start on the GitHub mirror"
    sleep 15
    tries=$((tries + 1))
  done
  gh run watch "$id" --repo "$repo" --exit-status > /dev/null < /dev/null ||
    fail "$tag: the linux build of $sha failed: https://github.com/$repo/actions/runs/$id"
  gh run download "$id" --repo "$repo" -n "gatekeeper-$linux" -D dist < /dev/null
  chmod 755 "dist/gatekeeper-$linux"
}

runs() {
  gh run list --repo "$repo" --workflow linux.yml --json databaseId,displayTitle \
    --jq ".[] | select(.displayTitle == \"linux $sha\") | .databaseId" < /dev/null
}

sums() {
  (cd dist && shasum -a 256 gatekeeper-* run > SHA256SUMS && cat SHA256SUMS)
  (umask 077 && printf '%s\n' "$RELEASE_SIGNING_KEY" > "$dir/release.key")
  minisign -S -s "$dir/release.key" -m dist/SHA256SUMS -t "$repo $tag $sha" < /dev/null
  verify
}

verify() {
  [ -x "$dir/farrier/bin/farrier" ] ||
    cargo install --quiet --locked --git "$farrier_git" --rev "$farrier_rev" --root "$dir/farrier" farrier
  "$dir/farrier/bin/farrier" release verify dist --repo "$repo" --tag "$tag" --sha "$sha" --bin gatekeeper \
    --key release.pub --key release-backup.pub
}

case "${1:-}" in
build)
  GATEKEEPER_BUILD=$sha cargo build --release --locked -p gatekeeper
  mkdir -p dist
  cp "${CARGO_TARGET_DIR:-target}/release/gatekeeper" "$bin"
  cp packs/core/files/run dist/run
  got=$("$bin" --version | tail -n 1)
  case "$got " in *" $version "*) ;; *) echo "--version says '$got', the package is $version" >&2; exit 1 ;; esac
  ;;
linux)
  fetch_linux
  ;;
sign)
  need_linux
  : "${MACOS_CERT_P12:?}" "${MACOS_CERT_PASSWORD:?}" "${ASC_API_KEY_P8:?}" "${ASC_API_KEY_ID:?}" "${ASC_API_ISSUER_ID:?}" "${RELEASE_SIGNING_KEY:?}"
  kc="$dir/release.keychain-db"
  trap 'security delete-keychain "$kc" 2>/dev/null; rm -rf "$dir"' EXIT
  pw=$(openssl rand -hex 16)
  security create-keychain -p "$pw" "$kc"
  security set-keychain-settings -lut 3600 "$kc"
  security unlock-keychain -p "$pw" "$kc"
  (umask 077 && printf %s "$MACOS_CERT_P12" | base64 --decode > "$dir/cert.p12")
  security import "$dir/cert.p12" -k "$kc" -P "$MACOS_CERT_PASSWORD" -T /usr/bin/codesign > /dev/null
  security set-key-partition-list -S apple-tool:,apple: -s -k "$pw" "$kc" > /dev/null
  others=$(security list-keychains -d user | tr -d '"')
  security list-keychains -d user -s "$kc" $others
  codesign --force --timestamp --options runtime --identifier gatekeeper --keychain "$kc" \
    --sign "Developer ID Application" "$bin"
  (umask 077 && printf %s "$ASC_API_KEY_P8" | base64 --decode > "$dir/asc.p8")
  ditto -c -k --keepParent "$bin" "$dir/gatekeeper.zip"
  out=$(xcrun notarytool submit "$dir/gatekeeper.zip" --key "$dir/asc.p8" --key-id "$ASC_API_KEY_ID" \
    --issuer "$ASC_API_ISSUER_ID" --wait --output-format json)
  echo "$out" | grep -q '"status" *: *"Accepted"' || { echo "notarization not accepted: $out" >&2; exit 1; }
  sums
  ;;
stage)
  out=$forge/$tag
  if [ -f "$out/SHA256SUMS.minisig" ]; then
    echo "$tag: staged already in $out, not replaced"
    exit 0
  fi
  need_linux
  verify
  mkdir -p "$out"
  cp dist/SHA256SUMS dist/gatekeeper-* dist/run "$out/"
  cp dist/SHA256SUMS.minisig "$out/.SHA256SUMS.minisig.part"
  mv "$out/.SHA256SUMS.minisig.part" "$out/SHA256SUMS.minisig"
  echo "$tag: signed at $sha, staged in $out for drover to publish on the GitHub mirror"
  ;;
mend)
  : "${RELEASE_SIGNING_KEY:?}"
  for d in "$forge"/v*/; do
    d=${d%/}
    [ -f "$d/SHA256SUMS.minisig" ] && [ ! -f "$d/gatekeeper-$linux" ] || continue
    tag=$(basename "$d")
    signed=$(sed -n 's/^trusted comment: //p' "$d/SHA256SUMS.minisig")
    sha=${signed##* }
    [ "$signed" = "$repo $tag $sha" ] || fail "$tag: its signature names '$signed', not '$repo $tag <sha>'"
    rm -rf dist && mkdir dist
    cp "$d"/gatekeeper-* "$d/run" dist/
    fetch_linux
    sums
    gh release upload "$tag" --repo "$repo" --clobber "dist/gatekeeper-$linux" dist/SHA256SUMS \
      dist/SHA256SUMS.minisig < /dev/null
    cp dist/SHA256SUMS "dist/gatekeeper-$linux" "$d/"
    cp dist/SHA256SUMS.minisig "$d/.SHA256SUMS.minisig.part"
    mv "$d/.SHA256SUMS.minisig.part" "$d/SHA256SUMS.minisig"
    echo "$tag: gatekeeper-$linux added and SHA256SUMS signed again at $sha, published on the GitHub mirror"
  done
  ;;
*)
  echo "usage: scripts/release.sh build|linux|sign|stage|mend" >&2
  exit 2
  ;;
esac
