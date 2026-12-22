# Branch rename
- Date: 2026-12-19
- Status: accepted

## Context
A branch often starts with a name that is not the good one. The rename needed a terminal.

## Feature
A local branch of the sidebar dropped on the button "rename" opens a dialog with the name of the branch: see [0004](../decision/0004-write-the-settings-of-the-branches.md).

- Enter or "Save" renames the branch. Esc or "Cancel" closes the dialog.
- "Save" is off when the name is empty or does not change.
- The worktrees that have the branch follow it, also when their folder is missing.
- The upstream of the branch stays, and the remote branch keeps its name.
- A [notification](notifications.md) gives the result.

## Examples
Good: `fix` becomes `fix/scroll`, and its upstream is still `origin/fix`.

Bad: a worktree has `fix`, and its HEAD shows a branch that does not exist any more.
