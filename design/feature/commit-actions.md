# Commit actions
- Date: 2026-12-22
- Status: accepted

## Context
The user prepares a branch before its pull request: the order of the commits, their number and their messages. See
[0025](../decision/0025-change-the-history-from-the-graph.md).

## Feature

### Selection
| Gesture on a commit | Result |
|---|---|
| Click | Selects this commit only. |
| Ctrl+click (Cmd on macOS) | Adds the commit to the selection, or takes it away. |
| Shift+click | Selects the commits between the two, by the first parents. A merge can be one of them. |
| Arrow keys, a parent link, or a click in the sidebar | Selects one commit only. |
| Right-click on a different commit | Selects this commit only, then opens the menu. |

### Menu of one commit
The menu has the actions of each checked out branch that has the commit. An action that is not possible does not show.
The reason of the order is in [0040](../decision/0040-main-first-in-the-menu-of-a-commit.md).

- `main` is first: its name, then its actions.
- Each other branch has one row with an arrow. The pointer on the row opens its actions on the right.
- A branch that is alone in the menu shows its actions at once, without a submenu.
- When `main` does not have the commit, or when no worktree has `main`, the menu has only the rows of the other branches.

| Action | Shows when | Result |
|---|---|---|
| Move up | The commit has a commit after it. | The commit goes after its child. |
| Move down | Its parent is not the first commit, and is not a merge. | The commit goes before its parent. |
| Reset to here… | The commit is not the last one. | The [soft reset](branch-reset.md). |
| Revert… | The commit is not a merge. | A new commit does the opposite, at the end of the branch. |

A commit without an action has no menu: the right-click only selects it. A [tag](tag-create.md) is created with a drag.

The message changes in the [details](commit-details.md#change-the-message).

### Changes of several commits
The panel on the right shows the number of the commits, their titles, and the files that they change together. A click
on a file shows one [diff](file-diff.md): from the parent of the oldest commit to the newest one. A line that one
commit adds and that another one removes does not show.

The commits must follow each other. If not, the panel tells it in place of the files.

### Menu of several commits
"Squash N commits…" makes one commit of them. The dialog has their messages, the oldest first. The commits must follow
each other in a checked out branch. If not, the menu tells it. The branches have the same order and the same submenus
as in the menu of one commit.

### Dialog
- A message has a text field. Ctrl+Enter confirms, and Enter adds a line. The button is off when the text is empty.
- A move has no dialog. When a remote has the commits, its text ends with "…" and a dialog gives the warning.
- The warning: "Warning: 2 commits already pushed. The next push needs git push --force-with-lease."

### Refusals
Nothing changes when:

- a commit has a conflict: the notification gives the commit and the files;
- the two commits of a move change the same lines;
- the worktree has changes that are not committed;
- the branch moved after the click;
- `commit.gpgsign` is on: gitkree does not sign.

### Undo
The notification has the button "undo": see [notifications](notifications.md#undo).

## Examples
Good: the user selects "login form" and "fix the login form", and squashes them. `feat/login` has one commit less, and
its files are the same. A click on "undo" brings the two commits back.

Bad: the menu of a commit shows "Move up" for `fix/typo`, a branch that no worktree has. The user does not see
which files the move changes.
