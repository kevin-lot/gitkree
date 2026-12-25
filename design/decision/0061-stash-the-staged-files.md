# 0061. Stash the staged files with git
- Date: 2026-12-25
- Status: accepted

## Context
The user puts work aside before a switch or a rebase, and did it in a terminal. A new kind of write needs a decision
([0064](0064-write-without-a-loss.md)), and so does a new use of the `git` program
([0052](0052-run-git-for-the-network-and-the-commit.md)).

## Decision
- **Three actions**: "Stash", "apply" and "drop stash". The app never makes a stash by itself.
- **"Stash" takes the staged files only**, as "Commit": the two buttons are side by side, so they act on the same files.
- **The `git` program** creates and applies a stash. Its commands run in the worker: they use no network, except the
  filter of the user. `git2` reads the list and drops a stash.
- **The checks come before the command**, because git does not do all or nothing:
  - `git stash push --staged` saves the stash, then fails when a staged file changed again on the disk. Such a file
    is refused. When git fails for another reason, the app drops the copy that git left.
  - `git stash push` ends a merge in progress. It is refused.
  - `git stash apply` leaves the marks of a conflict in the files. The app merges in memory first.
  - `git stash apply` writes over an ignored file, and restores only a part of the untracked files. A file in the way
    refuses the stash.
- **The config of the user does not change the result**: the commands compare the lines and the renames as libgit2,
  which looks for the conflicts, and they ignore `stash.index` and `apply.whitespace`.
- **A drop** asks for a confirmation. The notification gives the `git stash store` that brings the stash back.

## Other options
- `git2` for all: it cannot stash the staged files alone, and does not run the filters.
- "Stash" takes all the changes: the user stages two files, and three go away.
- "pop": it is "apply" then "drop stash", and the user cannot look at the result between the two.

## Consequences
- "Stash" needs git 2.35.
- A file that is staged in part cannot go in a stash.
- An applied stash gives files that are not staged, except the new ones, as in git.
