# Versioning and pinning

Releases are tagged `vMAJOR.MINOR.PATCH` and published as GitHub Releases of the public mirror
`jirathip-dev/gatekeeper`, downloadable without a token:
`https://github.com/jirathip-dev/gatekeeper/releases/download/v<version>/<file>` ([releases/github.md](releases/github.md)).
`pin latest` reads the mirror's release list (`api.github.com/repos/jirathip-dev/gatekeeper/releases`). Each
one carries the binary per target `gatekeeper-<target>`, the wrapper `run`, `SHA256SUMS` and its minisign signature
`SHA256SUMS.minisig`, checked against `release.pub`. Each pinned tool gatekeeper builds is its own GitHub Release,
tagged `tool-<name>-<version>-<key>`: `.../releases/download/tool-<name>-<version>-<key>/<file>`, each checked against
its sha256 in the pin. Releases up to 1.12.x were published to GitLab (`guyjrt/gatekeeper`, 1.10.x and older
`guyjrt/gatekeeper-releases`); those packages stay as they are, so a repo pinned to one keeps fetching with its own
wrapper. 1.13.0 and later are on GitHub only. `[pin]` holds the version and each target's sha256;
the wrapper refuses a binary that differs. To bump:

```
$ ./.gatekeeper/run pin <version>
```

It checks the signature, rewrites `[pin]` and the wrapper, and updates any legacy
`uses: …gates.yml@<sha> # v<version>` lines left in `.github/workflows/` (no release after v1.10.1 ships `gates.yml`;
only repos still calling an old `gates.yml` have such lines). Then run `check`: a stricter gate can turn the repo red
only in that one PR. `pin latest` pins the newest release whose signature verifies (no pre-release or draft). Drover
files the bumps: its scheduled job runs `pin --outdated` and, on exit 1, queues a bump whose lane runs `pin latest`,
fixes or baselines the new findings and lands it when green. `core/pin` fails an edited wrapper and, in repos that
still have one, any `uses:` line calling a gatekeeper workflow whose sha is not the pinned build's commit or whose
comment is not its version.

## Upgrading from 1.12.x or older

The `pin` of 1.12.x and older fetches only from GitLab, which has no 1.13.0 or later, so it cannot pin a GitHub
release. Upgrade once by hand from the repo root, with `curl` and `minisign`: it fetches the release's `run`,
`SHA256SUMS` and `SHA256SUMS.minisig`, checks the signature against `release.pub` and the wrapper against
`SHA256SUMS`, writes `[pin]` and the wrapper, then runs the new `pin` so any legacy `uses:` lines follow. It stops at
the first failed check, before anything is written. Set `v` to the release you want:

```sh
sh -eu <<'UPGRADE'
v=1.13.0
d=$(mktemp -d)
for f in run SHA256SUMS SHA256SUMS.minisig; do
  curl -sSfL -o "$d/$f" "https://github.com/jirathip-dev/gatekeeper/releases/download/v$v/$f"
done
cat > "$d/release.pub" <<'KEY'
untrusted comment: minisign public key B80191D7A4CAC3F0
RWTww8qk15EBuIqIvp8ZeEOhvIru6OcKE9dV8ym6BjUWD3hSVxb/6j8a
KEY
minisign -V -p "$d/release.pub" -m "$d/SHA256SUMS"
sha() { { sha256sum "$1" 2>/dev/null || shasum -a 256 "$1"; } | cut -d' ' -f1; }
[ "$(sha "$d/run")" = "$(sed -n 's/  run$//p' "$d/SHA256SUMS")" ]
awk '/^\[/ { skip = ($0 == "[pin]") } !skip' .gatekeeper/config.toml > "$d/config.toml"
{
  echo '[pin]'
  echo "version = \"$v\""
  sed -n 's/^\([0-9a-f]*\)  gatekeeper-\(.*\)$/\2 = "\1"/p' "$d/SHA256SUMS"
} >> "$d/config.toml"
cp "$d/config.toml" .gatekeeper/config.toml
cp "$d/run" .gatekeeper/run
chmod +x .gatekeeper/run
./.gatekeeper/run pin "$v"
UPGRADE
```

From then on `./.gatekeeper/run pin <version>` bumps as above.
