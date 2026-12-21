# Branch create
- Date: 2026-12-21
- Status: accepted

## Context
A fix starts at an old commit, or the user wants to keep a commit that no branch has. It needed a
terminal: see [0006](../decision/0006-create-a-branch.md).

## Feature
A right-click on a commit in the graph gives "Create branch…". On the label of a local branch, this
item comes after the menu of the branch.

### Dialog
- The title gives the short id of the commit: "Create a branch at 1a2b3c4d".
- One text field for the name. Enter or "Save" creates the branch. An empty name gives no change.
- Esc or "Cancel" closes the dialog.

### Result
| Case | Result |
|---|---|
| A new name | The branch starts at the commit. The notification says "Created fix at 1a2b3c4d". |
| A name that a branch has | Refused. The branch stays at its commit. |
| A name that is not valid, such as `a b` | Refused. |

No worktree changes, and the branch has no upstream.

## Examples
Good: the user right-clicks a commit of last week, and creates `fix/login`. The sidebar shows
`fix/login`, and a double-click switches to it.

Bad: the user writes `main`. The app refuses it: `main` stays at its commit.
