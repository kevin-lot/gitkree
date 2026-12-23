# 0035. Edit the URL of origin with a drag
- Date: 2026-12-23
- Status: accepted

## Context
The word "edit url" showed on the title of `origin` under the pointer, and a click opened the dialog
([0025](0025-change-the-history-from-the-graph.md)). The settings of a branch, "rename" and "set upstream", are buttons
that show during its drag ([0021](0021-the-look-of-the-app.md)). The same kind of action had two gestures.

## Decision
- The user drags the title of `origin` onto the button "edit url", under the remote branches. The word on the title goes
  away: it replaces the "edit url" of 0025.
- A button alone on its line is as wide as its text, as the ones of a commit
  ([0034](0034-put-the-buttons-of-a-commit-over-the-graph.md)).
- "add origin" stays a click: without `origin`, there is no title to drag.

## Other options
- Keep the word and add the drag: two gestures for one action.

## Consequences
- `drag.rs` has a third kind of dragged thing, `Origin`. No branch and no worktree accepts it.
- A new setting of `origin` is a button in `drop_zones.rs`.
