# Versioning and pinning

Releases are tagged `vMAJOR.MINOR.PATCH` and published only to the public GitLab project
`guyjrt/gatekeeper`, each version's files in its generic package registry, downloadable without a token:
`https://gitlab.com/api/v4/projects/guyjrt%2Fgatekeeper/packages/generic/gatekeeper/<version>/<file>`
([releases/gitlab.md](releases/gitlab.md)). Versions 1.10.x and older stay in `guyjrt/gatekeeper-releases`, where the
wrapper and `pin` fetch them. Each
one carries the binary per target `gatekeeper-<target>`, the wrapper `run`, `SHA256SUMS` and its minisign signature
`SHA256SUMS.minisig`, checked against `release.pub`. The pinned tools gatekeeper builds sit in the same project (older ones in `guyjrt/gatekeeper-releases`) under
`.../packages/generic/tool-<name>-<version>-<key>/1/<file>`, each checked against its sha256 in the pin. `[pin]` holds the version and each target's sha256;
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
