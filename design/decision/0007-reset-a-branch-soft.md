# 0007. Reset a branch, soft only
- Date: 2026-12-21
- Status: accepted

## Context
The app could not move a branch back. To undo the last commits of a branch, the user had to run
`git reset` in a terminal. git has three modes: `soft` keeps the index and the files, `mixed` keeps
the files, `hard` loses the changes that are not committed.

## Decision

### The mode
The app does only `git reset --soft`: the branch moves to a commit, and the index and the files of
its worktree stay. The difference between the old and the new commit shows as staged changes. The
user chose it: stage and unstage come next in the app, and replace `mixed`. No mode of the app loses
a file.

### The branch
- Any local branch can move, in "Reset branch to here" in the menu of a commit.
- A branch that a worktree has: the worktree keeps its index and its files.
- A branch that no worktree has only moves, as `git branch -f`.
- The reflog of the branch keeps the old commit. The notification gives it, to undo the reset.

### The safety
- The user confirms in a dialog. The branch must still be at the commit of the confirmation.
- A lock on the branch before the check: git cannot move it between the check and the write.
- A merge, a rebase or another operation of git in progress in the worktree refuses the reset, as
  git does.

### The place
`gitkree-core/src/reset.rs` does it with `git2`, without a `git` process. The worker runs it, then
loads the project again.

## Other options
- `mixed` and `hard`: `hard` loses files, and `mixed` is the soft reset then "unstage all".
- A reset of the branch of the main worktree only: the other worktrees need it too, and a branch in
  no worktree is the simple case.

## Consequences
- This decision adds to 0003 to 0006: the app also writes through `reset::soft`.
- A new mode of reset needs a new decision.
