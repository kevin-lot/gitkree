# 0051. One type for the move of a branch
- Date: 2026-12-24
- Status: accepted

## Context
Six actions move a branch: rebase, pull, cherry-pick, change of the history, undo and soft reset. The first five called
a function of `rebase.rs`, so a cherry-pick had an error of a rebase when its branch moved. The soft reset had its own
copy of the lock, of the check and of the write. A copy that forgets the check can lose a commit.

## Decision
- `branch_move.rs` has `BranchMove`: the branch, its old commit, its new commit, and the text of the reflog.
- `with_files` also puts the new files in the worktree of the branch. `branch_only` leaves the files, for a soft reset.
- The two lock the branch, then check that it still has its old commit. The lock comes before the files.
- `branch_move::Refusal` has the errors of the move. The `Refusal` of each action has it in `Move`.

## Other options
- A flag for the files: the call does not tell what it does.
- The checks before the move in the same type: they are different in each action.

## Consequences
- A new action that moves a branch uses `BranchMove`, and checks the worktree before.
