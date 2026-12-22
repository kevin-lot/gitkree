# 0026. The look of the graph
- Date: 2026-12-22
- Status: accepted

## Context
The branches of the worktrees did not stand out in the graph: only a small ring and a link icon marked them. Each
label had a background, so the graph looked full. A branch and its branch on a remote had two colors, and two
branches could have the same one. A row was 800 px wide at least: in a narrower window, the ages were out of the view.

## Decision

### Active branches
- An active branch is a branch that a worktree has, the main one or a linked one.
- Its label has a frame, and its line is thick. The other lines are thin. There is no ring any more.

### Labels
- No label has a background or an icon. The text of a branch has its color, also for a branch of a remote.
- It replaces the soft background and the gray labels of [0021](0021-the-look-of-the-app.md).
- The uncommitted changes have no label: their dashed line goes to the branch.
- The tags are gray, on the right, before the age. So all the messages start at the same place.

### Colors
- A local branch and its branch on a remote share one color.
- Two branches have different colors, as long as there are 12 or fewer.
- The colors are softer than before.

### Width
- A row is as wide as the view, and a long message ends with "…".

## Other options
- A full background for the active branches: too much color.
- A graph in gray and white only: two lines side by side are difficult to follow.
- Gray messages for the branches that are not active: the label and the line are sufficient.
- A color from the name only: it never changes, but two names can get the same one.

## Consequences
- A branch can change its color when a branch appears or goes away.
- The last commit of a worktree with a detached HEAD has no mark. Its line is thick.
- The core gives the numbers of the colors (`colors.rs`), and the app gives the colors (`graph_view.rs`).
