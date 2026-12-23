# Branch rebase
- Date: 2026-12-20
- Status: accepted

## Context
A branch that stays behind `main` needs a rebase before its merge. It needed a terminal.

## Feature
A local branch dropped on the name of a different branch opens a dialog: see
[0005](../decision/0005-rebase-a-branch-in-memory.md) and
[0017](../decision/0017-act-on-a-branch-with-a-drag.md).

### Dialog
- The title gives the two branches. The text tells what the rebase does, or why it is refused.
- The text gives the number of the commits that are written again. A warning gives the number of the
  ones that a remote branch already has.
- "Rebase" starts the rebase. Enter does not start it. Esc or "Cancel" closes the dialog.

### Commits that are already there
After a squash merge, the other branch has the changes of the first commits, or of all of them, in one commit
([0033](../decision/0033-skip-the-commits-of-a-squash-merge.md)).

- The rebase skips these commits, and writes only the next ones again.
- The dialog gives their number and the commit that has their changes. A list shows their titles with a line through
  them, then the titles of the commits to write again.

### Result
| Case | Result |
|---|---|
| All the commits apply | The branch moves, with the files of its worktree. The notification gives the old commit. |
| The other branch has all the changes of the branch | The branch moves forward to the other branch. |
| A commit has a conflict | Nothing changes. The notification gives the commit and the files. |
| The branch has no commit of its own | The branch moves forward to the other branch. |
| A branch moved after the confirmation | Refused. |

## Examples
Good: `fix` has 2 commits and starts from an old `main`. The dialog says "2 commits of fix will be
written again after main", and the graph then shows them above `main`.

Good: `feat/cart` starts from `feat/login`, and `shop` has `feat/login` as a squash merge. The rebase of `feat/cart` onto
`shop` writes only the commits of `feat/cart` again.

Bad: the second commit has a conflict, and the worktree stays with the first commit only.
