# 0054. Write the commits again in memory
- Date: 2026-12-24
- Status: accepted

## Context
A rebase of git stops at a conflict, and leaves the worktree in the middle of the operation. gitkree has no editor of
conflicts, so it cannot finish such a rebase.

## Decision
A rebase, a cherry-pick, a move, a squash, a revert and a new message use the same steps:

1. The plan: the refusals, and the number of the commits. The user confirms it when commits can be lost or are pushed.
2. The new commits, as objects in memory. No branch and no file changes. The first conflict stops the action.
3. The move of the branch, with `BranchMove` (`branch_move.rs`). It locks the branch, checks that it still has its old
   commit, puts the files in the worktree, then moves the branch. The lock comes before the files.

- `with_files` changes the files of the worktree. `branch_only` leaves them, for a soft reset.
- `commit.gpgsign` refuses the action: libgit2 does not sign. A rebase that is only a fast-forward is possible.
- An amend is a commit: it runs `git commit --amend`, for the hooks and the signature.
- The move of a commit is also refused when the final files are not the same.

## Other options
- `git rebase`: it stops in the middle at a conflict.
- The rebase functions of libgit2: in memory, they also drop the commits that were empty at the start.

## Consequences
- A new action that moves a branch uses `BranchMove`. When it changes the commits, its notification has an "undo".
- The author and the message of each commit stay. The committer changes, and a signature is lost.
- The other branches that have the old commits do not move. The reflog has the old commit.
- A custom merge driver is not used, and libgit2 does not see that a folder has a new name.
