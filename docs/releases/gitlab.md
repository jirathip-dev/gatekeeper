# Releases on GitLab

gatekeeper publishes to its own GitLab project, `guyjrt/gatekeeper`, through GitLab CI with no stored GitLab token:
`GITLAB_TOKEN` is gone. The only stored release secrets are Apple's (`MACOS_CERT_P12`, `MACOS_CERT_PASSWORD`,
`ASC_API_KEY_P8`, `ASC_API_KEY_ID`, `ASC_API_ISSUER_ID`) and `RELEASE_SIGNING_KEY`, the minisign key that signs
`SHA256SUMS` (checked against `release.pub` by farrier and the wrapper).

## The flow

1. A merge to main runs drover's `publish` pipeline (`.drover/pipelines/publish.toml`) on the Mac mini: `build`,
   then `sign` (codesign, notarize, minisign `SHA256SUMS`, then `farrier release verify`), then `stage` after the
   owner approves it. `stage` (`scripts/release.sh stage`) verifies again and copies the signed files into
   `~/forge/releases/gatekeeper/<tag>/`, `SHA256SUMS.minisig` written last. A folder that already holds it is
   left as it is.
2. drover dispatches a pipeline through the GitLab API with the variable `RELEASE_TAG` = `v<version>`, which starts
   `.gitlab-ci.yml`'s `release` job on the runner tagged `mini`. The mirror's tag push alone starts nothing.
3. The job (`scripts/gitlab-release.sh`) waits up to 30 minutes for `SHA256SUMS.minisig` in that folder and fails
   naming the path if it never comes. It uploads every file in the folder unchanged to the project's generic package
   registry, package `gatekeeper`, version `<version>` (no `v`), then creates the tag's release (notes:
   `docs/upgrading/<tag>.md`, else `gatekeeper <tag>`) with one link per file.

The job authenticates only with the job's own `CI_JOB_TOKEN` and uploads to the project it runs in. A rerun on the
same tag is safe: a file already in the registry is never replaced, an existing release is kept and only its missing
links are added.

Tools follow the same path: the `tools` pipeline's `stage` step (`scripts/tools.sh stage`) puts each built tool in
`~/forge/releases/gatekeeper/tools/<tool-tag>/`, `SHA256SUMS` last, and prints its `[asset.*]` pin. The `tools` job
(`scripts/gitlab-release.sh tools`) runs on each push to main on GitLab and uploads every staged tool not yet in the
registry; start a pipeline on main by hand (Build → Pipelines → Run pipeline) to upload one staged after the last
push. Tool pins made before this point at `guyjrt/gatekeeper-releases` and stay there.

## A release by hand

A tag whose dispatch failed, or whose commit has no `.gitlab-ci.yml` (v1.11.0), runs the same job by hand: once `~/forge/releases/gatekeeper/<tag>/` holds the signed files, open Build → Pipelines → Run pipeline on
`guyjrt/gatekeeper`, pick `main`, add the variable `RELEASE_TAG` = `<tag>` (for example `v1.11.0`) and run it. The
`release` job publishes that tag exactly as drover's dispatch would.

## Nightly

drover dispatches the nightly run through the GitLab API with `NIGHTLY` = `1`: the `nightly` job runs the
`when = "nightly"` gates on the runner tagged `mini`, or the tag in the variable `RUNNER`. On GitHub the same run is
`.github/workflows/nightly.yml`, started only by `workflow_dispatch` with an optional `runner` input (default
`ubuntu-latest`). Neither has a schedule: drover picks the host.

## One-time runner setup

On the Mac mini, by the owner:

1. `brew install gitlab-runner gitlab-release-cli` (the job checks for `release-cli`; `curl` ships with macOS).
2. On `guyjrt/gatekeeper`, Settings → CI/CD → Runners → New project runner, tag `mini`, then run the
   `gitlab-runner register` command it shows and pick the `shell` executor.
3. `brew services start gitlab-runner`.

The shell executor runs the job as the owner's user, so `$HOME/forge/releases/gatekeeper` is the folder the local
pipeline writes.
