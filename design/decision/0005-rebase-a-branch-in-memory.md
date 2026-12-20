# 0005. Rebase a branch in memory
- Date: 2026-12-20
- Status: accepted

## Context
A rebase needed a terminal. A rebase of git stops at a conflict and leaves the worktree in the middle
of the operation. gitkree has no editor of conflicts, so it cannot finish such a rebase.

## Decision
`gitkree-core/src/rebase.rs` does the rebase with `git2`, in three steps:

1. `plan` refuses the cases that are not safe, and counts the commits. The user confirms the plan.
2. `apply` writes the new commits as objects, with a cherry-pick in memory for each one. No branch and
   no file change. It stops at the first conflict.
3. When all the commits are written, it locks the branch, puts the new files in the worktree that has
   it, then moves it. A branch that changed, or that a different process locks, stops the rebase before
   the files change.

`apply` calculates the plan again, and refuses when it is not the plan that the user confirmed.

### The refusals
- The worktree of the branch has changes that are not committed, with the new files.
- An operation of git is in progress in this worktree, or a rebase of the branch in a different one.
- `commit.gpgsign` is on: libgit2 does not sign.
- The branch has merge commits: a rebase would remove them.
- The two branches have no common commit, or there is nothing to do.
- The worktree has a sparse checkout, or a filter of files with a driver, as in
  [0003](0003-switch-the-main-worktree.md).

## Other options
- `git rebase`: it needs git on the system, and stops in the middle at a conflict.
- The rebase functions of libgit2: in memory, they also drop the commits that were empty at the start.
- An editor of conflicts: it is a feature of its own.

## Consequences
- This decision adds to 0003 and 0004: the app writes through `checkout::switch`, `settings::apply` and
  `rebase::apply` only. A new write needs a new decision.
- The author and the message of each commit stay. The committer changes, and a signature is lost.
- A commit whose changes are already there is dropped.
- The hooks of git do not run, and a custom merge driver of `.gitattributes` is not used.
- libgit2 does not see that a folder has a new name: a file that a commit adds stays in the old folder.
- The other branches that have the old commits do not move.
- A rebase with a conflict leaves objects that no branch uses: `git gc` removes them.
- The reflog has the old commit of the branch.
