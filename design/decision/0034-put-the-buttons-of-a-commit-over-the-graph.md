# 0034. Put the buttons of a commit over the graph
- Date: 2026-12-23
- Status: accepted

## Context
The drag of a commit showed "new branch" and "new worktree" at the bottom of the sidebar
([0021](0021-the-look-of-the-app.md)). The commit is in the graph: the user crossed the window to drop it.

## Decision
- During the drag of one commit, the two buttons take the place of the titles of the graph. Each button is as wide as
  its text, from the left.
- The row of the titles has the height of the first line of the details. The lines below the two are aligned, and the
  rows do not move during a drag.
- "cherry-pick" stays on the local branches of the sidebar: the user drops the commit on one branch.
- The buttons of a branch stay under the sidebar: the drag starts there.

## Other options
- Buttons as wide as the graph: they are easy to reach, but too large for two short words.
- Buttons near the pointer: they cover the rows.

## Consequences
- `drop_zones.rs` has the buttons of the two places. `graph_view.rs` shows the ones of a commit.
- The drag of more than one commit has no button: the titles stay.
