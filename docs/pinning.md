# Versioning and pinning

Releases are tagged `vMAJOR.MINOR.PATCH` and published as GitHub Releases of the public mirror
`jirathip-dev/gatekeeper`, downloadable without a token:
`https://github.com/jirathip-dev/gatekeeper/releases/download/v<version>/<file>` ([releases/github.md](releases/github.md)).
`pin latest` reads the mirror's release list (`api.github.com/repos/jirathip-dev/gatekeeper/releases`). Each
one carries the binary per target `gatekeeper-<target>`, the wrapper `run`, `SHA256SUMS` and its minisign signature
`SHA256SUMS.minisig`, checked against `release.pub`. Each pinned tool gatekeeper builds is its own GitHub Release,
tagged `tool-<name>-<version>-<key>`: `.../releases/download/tool-<name>-<version>-<key>/<file>`, each checked against
its sha256 in the pin. Releases up to 1.13.x were published to GitLab (`guyjrt/gatekeeper`, 1.10.x and older
`guyjrt/gatekeeper-releases`); those packages stay as they are, so a repo pinned to one keeps fetching with its own
wrapper. `[pin]` holds the version and each target's sha256;
the wrapper refuses a binary that differs. To bump:

```
$ ./.gatekeeper/run pin <version>
```

It checks the signature, rewrites `[pin]`, the `uses: …gates.yml@<sha> # v<version>` lines and the wrapper. Then
run `check`: a stricter gate can turn the repo red only in that one PR. `pin latest` pins the newest release whose
signature verifies (no pre-release or draft). Drover files the bumps: its scheduled job runs `pin --outdated` and,
on exit 1, queues a bump whose lane runs `pin latest`, fixes or baselines the new findings and lands it when green.
`core/pin` fails a `uses:` line whose sha is not the pinned build's commit or whose comment is not its version, and an
edited wrapper.
