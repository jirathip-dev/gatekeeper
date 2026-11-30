# Workflows

All are `workflow_call`, called by commit with the tag as a comment.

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
