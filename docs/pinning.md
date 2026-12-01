# Versioning and pinning

Releases are tagged `vMAJOR.MINOR.PATCH`. Each one carries the binary per target, `SHA256SUMS` and its minisign
signature `SHA256SUMS.minisig`, checked against `release.pub`. `[pin]` holds the version and each target's sha256;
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
