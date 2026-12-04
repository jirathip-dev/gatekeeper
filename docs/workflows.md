# Workflows

All are `workflow_call`, called by commit with the tag as a comment. They are gone after v1.10.1: gatekeeper's own
CI and releases run as drover pipelines (`.drover/pipelines/`). A caller pinned to v1.10.1 or earlier keeps them.

| Workflow | What it does | Inputs |
|---|---|---|
| `gates.yml` | Plans the jobs, runs `check` per pack, leg and shard, then `gates / done` | `packs`, `runners`, `scope` (`auto`, `light`, `full`); secret `private-names` |
| `release.yml` | Builds, signs and publishes a binary release with `SHA256SUMS.minisig` | `bin`, `sha`, `branch`, `targets`, `build-env`, `version-check`, `allow-partial`, `prune-days`, `environment`, `key`, `tag`, `publish` |
| `testflight.yml` | Archives an Xcode project and uploads it to TestFlight | `project`, `scheme`, `platforms`, `upload`, `sign`, `xcode`, `runner`, `prepare`, `environment` |
| `supabase-deploy.yml` | Runs `supabase/migrations`, then applies migrations to dev or prod | `target`, `environment`; secret `SUPABASE_ACCESS_TOKEN` |

`gates.yml`'s `scope`:

- `auto` (the default): on a pull request, the gates its change can reach; on any other event, every gate.
- `light`: on a pull request, `auto` without the `[legs.*]` jobs, so only the cheap gates run and `gates / done`
  passes on them; on push, schedule or dispatch, the same as `auto`.
- `full`: every gate on every event, with no cache reads.

A caller that runs the full set only once a pull request carries the `merge-ready` label:

```yaml
    with:
      scope: ${{ contains(github.event.pull_request.labels.*.name, 'merge-ready') && 'full' || 'light' }}
```

## Body edits and superseded runs

A pull request's `edited` event (title or body, same head; `body_edit` in gatekeeper) runs only the gates that read the PR body:
`core/pr-body`, `core/hygiene`, `core/docs` and any gate whose step passes `{--pr-body}` or `{pr-body}`. Its plan
job first waits for the older runs at that head to finish. Its `gates / done` is then the newest full run's
verdict with those gates' lines replaced by the fresh ones. A body fix can turn the head green; a red full run
stays red, and with no full verdict at the head a body edit fails. Every full run's `gates / done` saves its
verdict as the `verdict` artifact.

A caller grants `actions: read`, so a body edit can read the full run, and cancels a pull request's older
head when a new one is pushed. A body edit neither cancels nor is cancelled by a full run. Push and schedule
runs are never cancelled. Pushes to `staging` share one group: the running staging run finishes, at most one
newer push waits, and a later push replaces the waiting one. A skipped staging commit gets no verdict of its
own, so a red staging run can cover several merges. Pushes to `main` and schedule runs each run on their own.
If your integration branch is not `staging`, put its name in place of `'staging'`:

```yaml
permissions:
  contents: read
  actions: read

concurrency:
  group: ${{ github.workflow }}-${{ github.event_name == 'pull_request' && format('pr-{0}-{1}', github.event.pull_request.number, github.event.action == 'edited' && 'body' || 'head') || github.event_name == 'push' && github.ref_name == 'staging' && 'push-staging' || github.run_id }}
  cancel-in-progress: ${{ github.event_name == 'pull_request' }}
```
