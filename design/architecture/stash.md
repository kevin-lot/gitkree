# Stash
- Status: applied

The [actions](../feature/stash.md#actions) are "Stash", "apply" and "drop stash". The `git` program creates
and applies a stash, in the worker. `git2` reads the list and drops a stash.

- "Stash" takes the staged files only, as "Commit": the two buttons are side by side, so they act on the same
  files. It needs git 2.35. Not all the changes: the user stages two files, and three go away.
- Not "pop": it is "apply" then "drop stash", and the user cannot look at the result between the two.
- An applied stash gives files that are not staged, except the new ones, as in git.

## The checks come before the command

git does not do all or nothing, so the app refuses these cases first:

| Command | What git does |
|---|---|
| `git stash push --staged` | It saves the stash, then fails when a staged file changed again on the disk. |
| `git stash push` | It ends a merge in progress. |
| `git stash apply` | It leaves the marks of a conflict in the files. The app merges in memory first. |
| `git stash apply` | It writes over an ignored file, and restores only a part of the untracked files. |

- When "Stash" fails for another reason, the app drops the copy that git left.
- The config of the user does not change the result. The apply compares the lines and the renames as libgit2,
  which looks for the conflicts, and ignores `stash.index`. The creation ignores `apply.whitespace`.
