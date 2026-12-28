# 0070. Write and sign the commits again
- Date: 2026-12-28
- Status: accepted

## Context
A rebase of git stops at a conflict, and leaves the worktree in the middle of the operation. So gitkree writes the new
commits itself, before the branch moves. libgit2 does not sign: with `commit.gpgsign`, all these actions were refused,
and the user did them in a terminal.

## Decision
A rebase, a cherry-pick, a move, a squash, a revert and a new message use the same steps:

1. The plan: the refusals, and the number of the commits. The user confirms it when commits can be lost or are pushed.
2. The new commits, as objects that no branch has. No branch and no file changes. The first conflict stops the action.
3. The move of the branch, with `BranchMove` (`branch_move.rs`). It locks the branch, checks that it still has its old
   commit, puts the files in the worktree, then moves the branch. The lock comes before the files.

- `with_files` changes the files of the worktree. `branch_only` leaves them, for a soft reset.
- **The signature**: with `commit.gpgsign`, `git commit-tree --gpg-sign` writes each commit (`new_commit.rs`). git
  reads the format (GPG or SSH) and the key in the config of the user. When it cannot sign, nothing changes.
- An amend is a commit: it runs `git commit --amend`, for the hooks and the signature.
- The move of a commit is also refused when the final files are not the same.

## Other options
- `git rebase`: it stops in the middle at a conflict.
- The rebase functions of libgit2: in memory, they also drop the commits that were empty at the start.
- `ssh-keygen` and `gpg`, started by the app: it must read all the options of the signature, as git does.
- `git commit-tree` also without a signature: one process for each commit, with no gain.

## Consequences
- A new action that moves a branch uses `BranchMove`. When it changes the commits, its notification has an "undo".
- New code writes a commit with `NewCommit`, or with `git commit` when the hooks must run.
- The author and the message of each commit stay. The committer changes. The signature is the one of the user, or none
  without `commit.gpgsign`.
- With a signature, the action starts git one time for each commit. The worker waits for it, also when the key asks in
  a window: the projects do not refresh in this time.
- The other branches that have the old commits do not move. The reflog has the old commit.
- A custom merge driver is not used, and libgit2 does not see that a folder has a new name.
