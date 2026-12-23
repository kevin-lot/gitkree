# 0040. Main first in the menu of a commit
- Date: 2026-12-23
- Status: accepted

## Context
The menu of a commit had a block of actions for each checked out branch that has the commit
([0025](0025-change-the-history-from-the-graph.md)). With many worktrees, the menu was very long, and the place of the
actions of `main` changed. Its corners were also as round as the ones of a dialog.

## Decision
- The actions of `main` are first, without a submenu.
- Each other branch has one row, with a submenu on the right.
- A branch that is alone in the menu has no submenu.
- `RADIUS_MENU` (4 px) gives the corners of a menu, of its rows and of a tooltip. `RADIUS_DIALOG` (12 px) stays for a
  dialog and for a notification.

This replaces the blocks of the menu of [0025](0025-change-the-history-from-the-graph.md), and the corners of a menu of
[0031](0031-one-scale-for-the-spaces.md).

## Other options
- The branch of the main worktree first: the first branch changes with a switch. The user chose the name `main`.
- A submenu for each branch, `main` too: one more step for the most frequent branch.

## Consequences
- A project whose branch has a different name, such as `master`, has only submenus when more than one branch has the
  commit.
- A new menu calls `theme::menu_rows`, also in each submenu.
