#!/bin/sh
set -eu
fail() {
  echo "gitlab-release: $*" >&2
  exit 1
}
token=${CI_JOB_TOKEN:?}
api=${CI_API_V4_URL:?}/projects/${CI_PROJECT_ID:?}
forge=$HOME/forge/releases/gatekeeper

upload() {
  for f in $(cd "$1" && ls | LC_ALL=C sort); do
    url=$api/packages/generic/$2/$3/$f
    if curl -fsS -o /dev/null -H "JOB-TOKEN: $token" "$url" 2> /dev/null; then
      echo "$2 $3: $f published already, not replaced"
      continue
    fi
    curl --fail -sS -o /dev/null -H "JOB-TOKEN: $token" --upload-file "$1/$f" "$url"
    echo "$2 $3: $f uploaded"
  done
}

if [ "${1:-}" = tools ]; then
  for d in "$forge"/tools/tool-*/; do
    [ -f "$d/SHA256SUMS" ] || continue
    upload "${d%/}" "$(basename "$d")" 1
  done
  exit 0
fi

command -v release-cli > /dev/null 2>&1 || fail "release-cli is not installed on this runner (docs/releases/gitlab.md)"
tag=${RELEASE_TAG:-${CI_COMMIT_TAG:-}}
case "$tag" in v[0-9]*) ;; *) fail "no v tag: set RELEASE_TAG or run on a v tag" ;; esac
d=$forge/$tag
waited=0
until [ -f "$d/SHA256SUMS.minisig" ]; do
  [ "$waited" -lt 1800 ] || fail "$d/SHA256SUMS.minisig did not appear within 30 min"
  sleep 30
  waited=$((waited + 30))
done
upload "$d" gatekeeper "${tag#v}"
base=$api/packages/generic/gatekeeper/${tag#v}
have=$(curl -sS -H "JOB-TOKEN: $token" -w '\n%{http_code}' "$api/releases/$tag")
code=$(printf '%s\n' "$have" | tail -n 1)
case "$code" in
  200) ;;
  404)
    notes=$(cat "docs/upgrading/$tag.md" 2> /dev/null || echo "gatekeeper $tag")
    release-cli create --tag-name "$tag" --name "gatekeeper $tag" --description "$notes"
    ;;
  *) fail "reading the $tag release answered HTTP $code" ;;
esac
for f in $(cd "$d" && ls | LC_ALL=C sort); do
  case "$have" in *"$base/$f\""*) continue ;; esac
  case "$f" in SHA256SUMS | SHA256SUMS.minisig) type=other ;; *) type=package ;; esac
  curl --fail -sS -o /dev/null -H "JOB-TOKEN: $token" --data-urlencode "name=$f" --data-urlencode "url=$base/$f" \
    --data-urlencode "link_type=$type" "$api/releases/$tag/assets/links"
done
echo "gitlab-release: $tag released from $d"
