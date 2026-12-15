# Lane colors
- Date: 2026-12-13
- Status: replaced by [branch-colors](branch-colors.md)

## Context
Each selected item had a vertical bar on the left of the graph, and the lanes had other colors, from
their index. The user had to compare the two to know which commits an item contains.

## Feature
The graph has no bar. The lanes and the commits have the color of a selected item, the same color as
in the sidebar.

### Color of a commit
- The first selected item that contains the commit gives its color.
- The item of the main worktree is the first one. The others keep the order of the sidebar.
- A commit that no selected item contains is gray.

So a commit has one color only: the graph does not show the other items that contain it. The number
of items with a color has a [limit](../limits.md).

### Color of a line
A line goes from a commit to its parent, and it has the color of the commit, not of the parent. When
some lines share a lane, the rule of the commit applies to all their items.

### Ring
A ring marks the last commit of a selected item. When this commit is the last one of more than one
item, the ring has the color of the first one.

## Examples
Good: `main` and `feat/x` are selected, and `main` is in the main worktree. The two commits that only
`feat/x` has are in its color, down to the fork. The commits below the fork have the color of `main`.

Bad: a line that crosses the row of a gray commit becomes gray on this row.
