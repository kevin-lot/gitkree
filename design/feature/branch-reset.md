# Branch reset
- Date: 2026-12-21
- Status: accepted

## Context
To undo the last commits of a branch, or to put them in one commit again, the user had to run
`git reset --soft` in a terminal. See [0007](../decision/0007-reset-a-branch-soft.md).

## Feature
A right-click on a commit in the graph gives "Reset branch to here", with the local branches that
are not on this commit. A branch opens the dialog.

### Dialog
- The title: "Reset <branch> to <short id>".
- The text gives the old and the new commit, then the files: "The files of <folder> stay. Their
  difference with the new commit shows as staged changes", or "No worktree has this branch: no file
  changes".
- "Reset" or Enter does it. "Cancel" or Esc closes the dialog.

### Result
| Case | Result |
|---|---|
| A branch of a worktree | The branch moves. The files and the index stay: the changes of the old commits are staged. |
| A branch in no worktree | The branch moves. |
| The branch moved after the dialog opened | Refused: "the branch moved after the confirmation". |
| A merge or a rebase in progress in its worktree | Refused, as git does. |

The notification gives the old commit: "Reset feature to 1a2b3c4d. It was at 5e6f7a8b".

## Examples
Good: the user resets `feature` to the commit before its last two commits. The two commits leave
the branch, and their changes are in the staged files of its worktree, ready for one new commit.

Bad: the reset writes the files of the commit in the worktree. The changes that are not committed
would be lost: the soft reset never touches the files.
