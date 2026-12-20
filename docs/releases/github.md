# Releases on GitHub

gatekeeper's releases and pinned tools are GitHub Releases of its public mirror, `jirathip-dev/gatekeeper`.
Building and signing stay on the Mac mini (`release = "local"`): the Apple certificates (`MACOS_CERT_P12`,
`MACOS_CERT_PASSWORD`, `ASC_API_KEY_P8`, `ASC_API_KEY_ID`, `ASC_API_ISSUER_ID`) and `RELEASE_SIGNING_KEY`, the minisign
key that signs `SHA256SUMS` (checked against `release.pub` by farrier and the wrapper), never go to GitHub. GitHub
holds no release secret.

## The flow

1. A merge to main runs drover's `publish` pipeline (`.drover/pipelines/publish.toml`) on the Mac mini: `build`,
   then `linux`, then `sign` (codesign, notarize, minisign `SHA256SUMS`, then `farrier release verify`), then `stage`
   after the owner approves it. `linux` (`scripts/release.sh linux`) waits until the commit is on the GitHub mirror,
   dispatches `.github/workflows/linux.yml` there with its sha (an `ubuntu-latest` build of
   `gatekeeper-x86_64-unknown-linux-gnu`, its `--version` checked) and downloads the binary into `dist/` with the
   host's `gh` login. A failed or missing linux build ends the step red with the run's link. `sign` and `stage` refuse
   a `dist/` without the linux binary and say so: a release is never signed or staged without it. `stage` (`scripts/release.sh stage`) verifies again and copies the signed files into
   `~/forge/releases/gatekeeper/<tag>/`, `SHA256SUMS.minisig` written last. A folder that already holds it is
   left as it is.
2. drover pushes the `v<version>` tag to the GitHub mirror. With `publish_releases = true` on that mirror, drover
   uploads the staged folder unchanged as the tag's GitHub Release (drover's release docs, "Public release asset
   mirroring"). A rerun only adds missing assets.
3. The wrapper and `pin` download from `https://github.com/jirathip-dev/gatekeeper/releases/download/v<version>/<file>`;
   `pin latest` lists `https://api.github.com/repos/jirathip-dev/gatekeeper/releases` and skips drafts,
   pre-releases and tags that are not `v<MAJOR.MINOR.PATCH>`.

## Mending a release without its linux binary

v1.13.0 was staged and published without `gatekeeper-x86_64-unknown-linux-gnu`. The `mend` pipeline
(`.drover/pipelines/mend.toml`, started only by hand: `drover pipeline start gatekeeper mend`, then the owner's
approval) runs `scripts/release.sh mend`. For each staged folder under `~/forge/releases/gatekeeper/` with no linux
binary, it reads the tag's commit from the signature's trusted comment, builds the linux binary there on the mirror
as above, writes `SHA256SUMS` over the staged binaries (their bytes unchanged) and the new one, signs it with
`RELEASE_SIGNING_KEY` for the same tag and commit, checks it with farrier, uploads the three files to the tag's
GitHub Release with `gh release upload --clobber`, then puts them in the folder, `SHA256SUMS.minisig` last. A folder
that has the linux binary is left as it is, so a second run does nothing.

## Tools

A merge to main also runs the `tools` pipeline (`.drover/pipelines/tools.toml`): `build` (`scripts/tools.sh build`)
builds each tool in `packs/*/tools/*.toml` with a `[build]` recipe whose tag `tool-<name>-<version>-<key>` is neither
pinned nor published; `stage` (`scripts/tools.sh stage`, owner-approved) puts its archives and `SHA256SUMS` in
`~/forge/releases/gatekeeper/tools/<tag>/`, `SHA256SUMS` last, prints the `[asset.*]` pin and publishes the folder as
the GitHub Release `<tag>` of the mirror (`gh release create --latest=false`, with the host's `gh` login). A tag whose
release already has `SHA256SUMS` is never built, staged or uploaded again.

A tool pinned before the move to GitHub has no GitHub Release yet: `stage` copies its archives from the old GitLab
packages, checks each against the sha256 its pin names, and publishes them under the same tag, so the pins keep their
sums. An archive whose sha256 differs is refused and nothing is published.

## Nightly

drover dispatches `.github/workflows/nightly.yml` on the GitHub mirror (`nightly = "mirror:github"`). It is started
only by `workflow_dispatch`, with an optional `runner` input (default `ubuntu-latest`), and has no schedule.

## GitLab

GitLab (`guyjrt/gatekeeper`) is a push-only backup: the repo has no `.gitlab-ci.yml`, so nothing runs there. The
releases up to 1.12.x and the tools published there before stay in its package registry, untouched, so a repo pinned
to 1.12.x or older keeps fetching with its own wrapper (1.13.0 and later are on GitHub only). The GitLab runner and
`release-cli` set up for the retired `release`, `tools` and `nightly` jobs are no longer used.
