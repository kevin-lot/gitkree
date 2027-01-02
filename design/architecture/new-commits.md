# Commits written again
- Status: applied

A rebase, a cherry-pick, a move, a squash, a revert and a new message first write the new commits, as objects
that no branch has. The first conflict stops the action, and no branch and no file changed. Then the branch
moves. Not `git rebase`: it stops at a conflict, in the middle of the operation. The user can still
[start with the conflict](conflicts.md).

- New code writes a commit with `NewCommit` (`new_commit.rs`), or with `git commit` when the hooks must run,
  as for an amend.
- The author and the message of each commit stay. The committer changes.
- A move of a commit is also refused when the final files are not the same.
- The other branches that have the old commits do not move.
- Not the rebase functions of libgit2: in memory, they drop the commits that were empty at the start.
- A custom merge driver is not used, and libgit2 does not see that a folder has a new name.

## The move of a branch

An action that moves a branch to another commit uses `BranchMove` (`branch_move.rs`), also a pull, a reset and
an undo. It locks the branch, checks that the branch still has its old commit, puts the files in the worktree,
then moves the branch. The lock comes before the files: a branch that cannot move must not leave new files
behind.

- `with_files` changes the files of the worktree. `branch_only` leaves them, for a soft reset.
- An action that changes the commits gives an [undo](../feature/commit-actions.md#undo) in its notification.
  The reflog also has the old commit.

## The signature

With `commit.gpgsign`, `git commit-tree` writes each commit, and git reads the format and the key in the
config of the user. When it cannot sign, nothing changes.

- Not `ssh-keygen` or `gpg` started by the app: it must read all the options of the signature, as git does.
- Not `git commit-tree` without a signature too: one process for each commit, with no gain.
- The worker waits for these processes, also when the key asks in a window: the projects do not refresh in
  this time.

## Rebase, and not merge

The app makes no merge commit. There is one way to put a branch on a different one: the rebase. To move `main`
forward, the user rebases `main` onto the branch: without a commit of its own, `main` only moves forward. Not
a button "Land in main": it is one more way for this case.

- The settings `pull.rebase` and `branch.<name>.rebase` have no effect in the app.
- A branch with merge commits is not rebased: the rebase would remove them. It is possible only when the other
  branch already has all its changes.

## The commits of a squash merge

A squash merge writes one commit with another id, so git does not see that the work is there. `squash.rs` does
the squash again in memory, on the parent of each commit of the other branch: the same files prove that the
commits are in it. The rebase skips these commits, and the deletion of a local branch does not count them as
lost.

- Not `git patch-id`: it misses the branch when the other branch changed a line near the changes before the
  merge.
- Not the data of the pull request on GitHub: it needs an access to GitHub, and works for one host only.
- A squash merge that the user changed is not always found. The rebase can then have a conflict, which changes
  nothing.
- When the other branch reverted the squash merge, the commits are not skipped.
- The deletion of a branch of a remote does not use this search.
