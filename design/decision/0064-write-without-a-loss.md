# 0064. Write in a repository without a loss
- Date: 2026-12-25
- Status: accepted

## Context
At first, gitkree only read the repositories ([0001](0001-rust-egui-libgit2.md)). Now it writes in them: a branch, an
index, the files of a worktree. A mistake can lose work that is not committed, or commits.

The first version of this decision refused each loss of a change that is not committed. The user then needed a terminal
or an IDE to discard a file.

## Decision
- **An action does all or nothing.** A refusal changes nothing, and tells the reason.
- **No action loses a change that is not committed, except the discard of a file and the
  [abort](0063-resolve-a-conflict-in-the-files.md).** The checkout of the other actions is in safe mode. There is no
  `--force`, no hard reset and no stash made by the app.
- **A discard** takes one file that is not staged, and asks for a confirmation:
  - The dialog tells what the file becomes: its staged version, the one of the last commit, or no file. When this
    changes before the click, nothing changes on the disk.
  - The confirmation needs a click on a red button: Enter does nothing, because there is no undo.
  - It does not delete a file that git does not track to put back another one: it is refused.
- **A branch is in one worktree only**, as in git. The app reads the HEAD of the worktrees in the `.git` folder: a
  worktree whose folder is missing keeps its branch until a prune.
- **An operation in progress** (merge, rebase, bisect…) refuses a switch, a commit and the move of a branch. It does not
  refuse the staging of a file: this resolves a conflict.
- **A sparse checkout, or a filter with a driver** such as Git LFS, refuses an action that writes the files of a
  worktree: libgit2 does not know them. A filter also refuses the staging of its files. A driver alone in the global
  config refuses nothing.
- **A deletion asks for a confirmation**, with the commits that are lost. The write is for the commit that the dialog
  showed: when the branch moved since, nothing changes.
- An upstream can be a remote branch that does not exist yet. libgit2 refuses it, so the app writes
  `branch.<name>.remote` and `branch.<name>.merge` itself.

## Other options
- A `--force` choice in the dialogs: a click could lose work. The user can use git for this rare case.
- A mixed reset: the soft reset then "unstage all" does the same.
- A prune at each load: the app would write without a request of the user.

- "discard all": one click could lose the work of a day.
- A copy of the discarded file, for an undo: the app would keep files that git does not know. The stash does this.

## Consequences
- A new kind of write needs a decision.
- The hooks of git do not run for the actions of libgit2, such as `post-checkout`. The submodules do not change.
- The removal of a worktree checks the changes, then deletes the folder: a file written between the two is lost.
