# 0055. Rebase, and not merge
- Date: 2026-12-24
- Status: accepted

## Context
A branch goes into `main`, or gets the commits of `main`. A squash merge writes the commits of a branch as one commit
with an other id, and git does not see that the work is there. In the history of gitkree, `git rebase` fails on 46 of
the 70 branches after their squash merge.

## Decision
- The app makes no merge commit. There is one way to put a branch on a different one: the rebase. To move `main`
  forward, the user rebases `main` onto the branch: without a commit of its own, this is a fast-forward.
- A branch with merge commits is not rebased: the rebase would remove them.
- `squash.rs` finds the first commits of a branch that the other branch already has. It does the squash merge again in
  memory, on the parent of each commit of the other branch: the same files prove that the commits are in it. The rebase
  skips these commits, and the deletion of a branch does not count them as lost.

## Other options
- A button "Land in main": one more way for one case of the rebase.
- `git patch-id`: it misses the branch when the other branch changed a line near the changes before the merge.
- The data of the pull request on GitHub: it needs a token, and works for one host only.

## Consequences
- The settings `pull.rebase` and `branch.<name>.rebase` have no effect in the app.
- A squash merge that the user changed is not always found. The rebase is then as before: a conflict changes nothing.
- When the other branch reverted the squash merge, the commits are not skipped.
- The deletion of a branch of a remote does not use this search.
