# Writes without a loss
- Status: applied

An action on a branch, an index or the files of a worktree does all or nothing. A refusal changes nothing, and
tells the reason. Only an error of the disk can stop the write of the files halfway.

A new kind of write in a repository needs a draft in this folder first, and the yes of the user.

## The changes that are not committed

No action loses them, except a [discard](../feature/commit.md#discard) and an [abort](conflicts.md). The
checkout of the other actions is in safe mode, and the app makes no stash by itself.

- A discard takes one file that is not staged. Its order holds the effect that the dialog told: when the
  effect changed before the click, nothing changes on the disk.
- A discard never deletes a file that git does not track to put back another one: it is refused.
- Not "discard all": one click could lose the work of a day.
- Not a copy of the discarded file for an undo: the app would keep files that git does not know. A
  [stash](stash.md) does this.
- Not a choice `--force` in the dialogs: a click could lose work, and the user has git for this rare case.
- Not a mixed reset: the soft reset, then "unstage all", does the same.

## What refuses an action

- **A branch is in one worktree only**, as in git. The app reads the HEAD of the worktrees in the `.git`
  folder: a worktree whose folder is missing keeps its branch until a prune. Not a prune at each load: the app
  would write without a request of the user.
- **An operation in progress** (merge, rebase, bisect…) refuses a switch, a commit, a stash and the move of a
  branch. It does not refuse the staging of a file: this resolves a conflict.
- **A sparse checkout, or a filter with a driver** such as Git LFS, refuses an action of libgit2 that writes
  the files of a worktree: libgit2 does not know them. A filter also refuses the staging of its files. A
  driver in the config that no attribute uses refuses nothing.

## The deletion of a branch

The user confirms it, with the commits that are lost. The write is for the commit that the dialog showed: when
the branch moved since, nothing changes.

## Limits

- The hooks of git do not run for the actions of libgit2, such as `post-checkout`. The submodules do not
  change.
- The removal of a worktree checks the changes, then deletes the folder: a file written between the two is
  lost.
- libgit2 refuses an upstream that does not exist yet, so the app writes `branch.<name>.remote` and
  `branch.<name>.merge` itself.
