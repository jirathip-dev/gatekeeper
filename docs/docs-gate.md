# The docs gate

`core/docs` is on in every repo with the core pack, with no config. It reads `README.md`, `docs/**/*.md`,
`skill/**/*.md`, `CLAUDE.md`, `AGENTS.md` and `.drover/*.md`. A backticked path must exist (a missing one under a
folder git ignores passes), a markdown link must resolve, and a name a set claims must be in that set. A design
record (`docs/architecture/**`, `docs/design/**`) gets the link check only. Agent text (`skill/**/*.md`) must match a
`generated` glob of `.drover/arch.toml`. A finding has no line number, so `baseline core/docs` lists old hits and an
edit above one changes nothing. No key removes a default path; the way out is `[off]` with a reason. Every key of
`[docs]` in `.gatekeeper/config.toml` is optional:

| Key | Meaning |
|---|---|
| `also` | more docs, beside the defaults |
| `skip` | backticked spans that are not read |
| `watch` | source files whose added or removed keys need a changed doc line (or `no doc: <why>` in the PR body) |
| `watch_skip_heads` | Head branches (the checked-out branch, from git) whose runs skip only the `watch` check, as `["release/*"]` for release PRs whose changes passed it on the way in; the run note says so |
| `generated` | more agent text that must be listed as generated |
| `[docs.records]` | `glob = "reason"`: more records, links only |
| `[docs.written]` | `glob = "reason"`: agent text written by hand |
| `[docs.names]` | `run` (a command) or `file` (a generated file) printing `<set> TAB <name> [TAB <description>]` lines, and `[docs.names.sets]`: each set's prefixes, as `"core/{name}"` |

An excuse that matches no file is a finding. In a set whose lines carry descriptions, a name with none and two names
with one description are findings. This repo's own sets come from `scripts/names.sh`: its verbs and each pack's
gates.
