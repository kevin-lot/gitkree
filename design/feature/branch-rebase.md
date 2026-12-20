# Branch rebase
- Date: 2026-12-20
- Status: accepted

## Context
A branch that stays behind `main` needs a rebase before its merge. It needed a terminal.

## Feature
"Rebase onto…", in the menu of a right-click on a local branch, opens a dialog: see
[0005](../decision/0005-rebase-a-branch-in-memory.md).

### Dialog
- A list gives the other local branches and the remote branches, `main` and `master` first. A text
  field finds a branch in the list.
- A click on a branch shows what the rebase does, or why it is refused.
- The text gives the number of the commits that are written again. A warning gives the number of the
  ones that a remote branch already has.
- "Rebase" starts the rebase. Enter does not start it. Esc or "Cancel" closes the dialog.

### Result
| Case | Result |
|---|---|
| All the commits apply | The branch moves, with the files of its worktree. The notification gives the old commit. |
| A commit has a conflict | Nothing changes. The notification gives the commit and the files. |
| The branch has no commit of its own | The branch moves forward to the other branch. |
| A branch moved after the confirmation | Refused. |

## Examples
Good: `fix` has 2 commits and starts from an old `main`. The dialog says "2 commits of fix will be
written again after main", and the graph then shows them above `main`.

Bad: the second commit has a conflict, and the worktree stays with the first commit only.
