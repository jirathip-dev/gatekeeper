# Hotspots, week of 2026-12-14 (#358)

## Summary

Decision: the tools script stays one file with no mark. Its five pull requests are one move of the release
channel, from Actions to GitLab and on to the GitHub mirror (#300 to #352), and that move is done. Each step
rewrote the same few lines, and no other pull request was open on the file. Nothing in it is a list, generated or shared.
Slices: one pull request that carries this record only. No script, test or config line changes.
Open questions: one. The script's GitLab copy path does one migration only. Once the first tools stage on main
has published the four pinned tags on GitHub, file the issue that deletes it?

## Read in this order

| File | What |
|---|---|
| `usage.md` | what the pull request, the next report and the next channel change do |
| `adr.md` | the question, what the five pull requests did, the options, the decision, the `.drover/arch.toml` lines |
| `shapes.md` | the plan line the script's steps share, and a tool tag's states |
| `boundaries.md` | which step calls which helper, which part a channel change edits, the order of judging |

## The file

| File | PRs | Why it is on the report | Ruling |
|---|---|---|---|
| `scripts/tools.sh` | 5 | created by #304 on 12-04; #308, #334 and #353 each moved the publish channel, and #336 passed the build its root | no change, no mark; leaves the report when this record is approved (drover #2371 counts from the ruling), and on the count on 12-18 at 21:56 |

## On one screen

```
 scripts/tools.sh, 116 lines
   plan       packs/*/tools/*.toml  -> one line per [build] tool      untouched by the channel moves
   build      plan -> dist/<tag>/                                     #336 only (REPO_ROOT)
   published  does <tag>'s SHA256SUMS answer on the channel?          #308 #334 #353: the channel
   stage      dist/ or a GitLab copy -> forge -> the channel           #334 #353: the channel
   copy       pinned on GitLab, not yet on GitHub -> forge             #353: one migration, dead after one stage run
```

## What it never does

- Split the script, add a file, a folder, a generator or a `.drover/arch.toml` line.
- Change `scripts/release.sh`, a pipeline, a tool file or a test.
- Delete `copy` now: the four pinned tags are not on GitHub yet (no tools stage has run since #353).
