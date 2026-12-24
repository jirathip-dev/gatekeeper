# ci/bugs: each linked bug with its fix taken out

A test named `bug_<n>_…` says it guards the fix of issue `<n>`. The patch with that number takes only that fix out, and
the test must then fail. The `Run:` line names the crate and the test target, `--lib` or `--test <target>`; every test
with that number must be in it, and every one must fail.

- `local/bug-links`, on every change: each such test has a patch that runs its target and still applies to the code.
- `local/bug-proofs`, on Saturdays: the tests pass with every fix in; then each patch is applied alone in a copy of the
  tree, and all its tests must build and fail.

A change that moves a fixed line can stop its patch from applying. Cut it again: undo only the fix in the working tree,
write `git diff -U1` under the `Run:` line, restore the tree, then run `sh scripts/bug-proofs.sh prove <n>`.
