# ADR: hotspots, week of 2026-12-14: the tools script, one finished channel move (#358)

## Summary

Decision: the tools script stays one file with no mark. Its five pull requests are one move of the release
channel, from Actions to GitLab and on to the GitHub mirror (#300 to #352), and that move is done. Each step
rewrote the same few lines, and no other pull request was open on the file. Nothing in it is a list, generated or shared.
Slices: one pull request that carries this record only. No script, test or config line changes.
Open questions: one. The script's GitLab copy path does one migration only. Once the first tools stage on main
has published the four pinned tags on GitHub, file the issue that deletes it?

## Status

Proposed 2026-12-15 (architect lane). Nothing is built. Read `usage.md` first.

## Question

The report names one file, `scripts/tools.sh`, in 5 of the 25 counted pull requests, with no predicted conflict
and no update round. Does each new pull request have to write there, so the file needs a new layout, or did one
cause run its course?

## What the code says first

The count was reproduced here from `git log` over the 14 days: 5. The merged pull request is in brackets.

| Pull request | Date | What it wrote in `tools.sh` | Kind |
|---|---|---|---|
| #300 (#304) | 12-04 | created it: 81 lines, the Actions `tools.yml` ported to a drover pipeline that publishes to GitLab | channel |
| #191 (#308) | 12-05 | the GitLab project moved, and the published check read the package registry | channel |
| #334 | 12-09 | upload moved to a GitLab tag job: `publish` became `stage` into the forge folder | channel |
| #336 | 12-09 | `REPO_ROOT` passed to `[build]` scripts, with the tag key kept stable | build |
| #352 (#353) | 12-14 | publish moved to the GitHub mirror: `published`, `pinned`, `put`, `copy`, `built`, `gh release create` | channel |

- Four of the five are one move: where tools are published and where a pin points. Each step rewrote the same
  places, `published`, the stage loop and the printed pin url. #352 closed it: GitLab is push-only and has no CI
  (`docs/releases/github.md`).
- The one other edit, #336, is on `build` and the key in `plan`.
- No pull request added an entry to anything. The script has no list a feature appends to: the tools it builds
  are read from `packs/*/tools/*.toml` by a glob, and that folder is already one file per tool.
- `scripts/release.sh` took the same moves and has 4 counted pull requests.
- No open branch edits the file today (`git diff origin/staging...<branch>` over every remote branch).
- `copy` exists only to move the four tools pinned before #352 (anti-slop-swift, farrier, libde265, sqlx-cli)
  from GitLab's registry to GitHub Releases under the same tags and sums. `~/forge/releases/gatekeeper/tools/`
  does not exist on the main host yet, so no tools stage has run since #353 and the four are not yet on GitHub.
- By count alone the file falls to 4 on 12-18 at 21:56 (+07:00), when #304 passes out of the 14 days.

## Options

| Option | Verdict |
|---|---|
| A. Split it per step: `tools/plan.py`, `tools/build.sh`, `tools/stage.sh` | No. A channel move edits `published`, which both steps call, and the stage loop, so it still edits two or three files. Three files to read for 116 lines, and nothing appends there. |
| B. Put the channel in data (a `channel.toml` the script reads) | No. Every move changed *how* to publish (a REST upload, a CI job, `gh release create`), not only a url. The data file would carry code. Nothing is moving the channel now. |
| C. Mark it `shared` under a `[[size]]` limit | No. No rule makes it the only place for anything a feature adds. A mark that means nothing hides one that does. |
| D. Delete `copy` and the GitLab line now | No, not yet. It is the only way the four pinned tags get onto GitHub, and it has not run. |
| E. No change, no mark. Approving this record is the ruling. | **Yes.** |

## Decision

1. **`scripts/tools.sh` stays as it is**: one file, no split, no `frozen`, `generated` or `shared` mark.
2. **The cause is closed.** The channel move ended with #352. A new move of the release channel is a feature of its
   own and edits this script and `release.sh` on purpose. It is not a hotspot to convert.
3. **`copy` is migration code with one job.** It goes once the four tags answer on GitHub. That is the open
   question, not a slice of #358: the condition depends on the owner approving the tools stage card.
4. **One line joins the order of judging** (`boundaries.md`): a file whose counted pull requests are one finished
   migration, with no list in it, gets no layout change. Its count resets at the ruling.

Shapes: `shapes.md`. Boundaries: `boundaries.md`.

## Consequences

- The file leaves the report when the owner approves this record (drover counts its merges from the ruling,
  drover #2371), and on the count on 12-18 even without it.
- A report that lists it again needs new pull requests on it after the ruling. Five such pull requests mean a new
  cause, which is judged as new.
- Until `copy` goes, the script keeps the GitLab registry urls. It needs no GitLab login: the reads are anonymous
  and public.
- No file under `src/`, `tests/`, `scripts/` or `.drover/` changes. No behaviour changes.

## How the pull request proves it

```
git diff origin/staging --stat -- . ':!docs/architecture/hotspots-2026-12-14'   # empty
git log --since=2026-12-01 --format=%h -- scripts/tools.sh | wc -l             # 5, all listed above
```

- After approval, `drover hotspots gatekeeper` does not list `scripts/tools.sh`.

## Slices

One pull request for #358 on this branch. It carries this folder and nothing else.

| # | Commit | Decisions |
|---|---|---|
| 1 | this record (already on the branch) | 1 to 4 |

## The `.drover/arch.toml` lines

The pull request adds none. Nothing is a list, so nothing is frozen or collected. Nothing is written by a tool, so
nothing is generated. Nothing is a meeting point, so nothing is shared.

- No collected folder and no old list. The tools the script reads are already one file per tool in
  `packs/*/tools/`, a folder read by glob.
- No line names `scripts/tools.sh`.
