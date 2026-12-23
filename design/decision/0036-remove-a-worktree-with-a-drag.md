# 0036. Remove a worktree with a drag
- Date: 2026-12-23
- Status: accepted

## Context
A gray trash icon was on the name of each linked worktree at all times, for an action that is rare
([0021](0021-the-look-of-the-app.md)). The deletion of a branch and the URL of `origin`
([0035](0035-edit-the-url-of-origin-with-a-drag.md)) are buttons that show during a drag.

## Decision
- The user drags the name of a linked worktree onto the red button "remove worktree", under the remote branches. It
  replaces the trash icon of 0021, and "A worktree cannot be dragged" of
  [0017](0017-act-on-a-branch-with-a-drag.md).
- A button alone on its line is in the middle of the sidebar, also "edit url". It stays as wide as its text.
- The confirmation and the refusals of [0010](0010-remove-a-worktree.md) stay the same.
- The name of the main worktree cannot be dragged: nothing removes it.

## Other options
- Keep the icon and add the drag: two gestures for one action.

## Consequences
- A worktree, a branch and `origin` have the same gesture for their rare actions: the drag onto a button.
- No place of the sidebar accepts a worktree: only the button does.
