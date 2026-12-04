#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
repo=jirathip-dev/gatekeeper
project=${GITLAB_PROJECT:-guyjrt%2Fgatekeeper}
api=https://gitlab.com/api/v4/projects/$project
farrier_git=https://github.com/jirathip-dev/farrier
farrier_rev=04d7a80c55bee4082cb6dd985b71db18d482158f
triple=aarch64-apple-darwin
bin=dist/gatekeeper-$triple
version=$(sed -n '/^\[workspace.package\]/,/^\[/s/^version = "\(.*\)"/\1/p' Cargo.toml)
tag=v$version
sha=$(git rev-parse HEAD)
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT

verify() {
  [ -x "$dir/farrier/bin/farrier" ] ||
    cargo install --quiet --locked --git "$farrier_git" --rev "$farrier_rev" --root "$dir/farrier" farrier
  "$dir/farrier/bin/farrier" release verify dist --repo "$repo" --tag "$tag" --sha "$sha" --bin gatekeeper \
    --key release.pub --key release-backup.pub
}

case "${1:-}" in
build)
  GATEKEEPER_BUILD=$sha cargo build --release --locked -p gatekeeper
  rm -rf dist && mkdir dist
  cp "${CARGO_TARGET_DIR:-target}/release/gatekeeper" "$bin"
  got=$("$bin" --version | tail -n 1)
  case "$got " in *" $version "*) ;; *) echo "--version says '$got', the package is $version" >&2; exit 1 ;; esac
  ;;
sign)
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
  (cd dist && shasum -a 256 gatekeeper-* > SHA256SUMS && cat SHA256SUMS)
  (umask 077 && printf '%s\n' "$RELEASE_SIGNING_KEY" > "$dir/release.key")
  minisign -S -s "$dir/release.key" -m dist/SHA256SUMS -t "$repo $tag $sha" < /dev/null
  verify
  ;;
publish)
  : "${GITLAB_TOKEN:?}"
  (umask 077 && printf 'PRIVATE-TOKEN: %s\n' "$GITLAB_TOKEN" > "$dir/auth")
  if curl -fsS -o /dev/null -H @"$dir/auth" "$api/releases/$tag" 2> /dev/null; then
    echo "$tag: published already, not replaced"
    exit 0
  fi
  verify
  links='[]'
  for f in dist/*; do
    name=$(basename "$f")
    url="$api/packages/generic/gatekeeper/$version/$name"
    curl -fsS -o /dev/null -H @"$dir/auth" --upload-file "$f" "$url"
    links=$(printf '%s' "$links" | jq -c --arg n "$name" --arg u "$url" '. + [{name: $n, url: $u, link_type: "package"}]')
  done
  jq -n --arg t "$tag" --arg s "$sha" --argjson l "$links" '{tag_name: $t, ref: $s, name: $t, description: $s, assets: {links: $l}}' > "$dir/release.json"
  curl -fsS -o /dev/null -H @"$dir/auth" -H 'Content-Type: application/json' --data @"$dir/release.json" "$api/releases"
  echo "$tag: published at $sha"
  ;;
*)
  echo "usage: scripts/release.sh build|sign|publish" >&2
  exit 2
  ;;
esac
