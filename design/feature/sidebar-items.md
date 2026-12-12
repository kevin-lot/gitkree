# Sidebar items
- Date: 2026-12-12
- Status: accepted

## Context
The user wants to see the history of any branch in the graph, also of a remote branch such as
`origin/main`, and not only of a worktree. A tree of the branches gave too much information for
now.

## Feature
The sidebar shows, for each project, one flat list of items, sorted by name (case does not
count).

### Items
| Item | Icon | Key |
|---|---|---|
| Local branch | branch (Phosphor `git-branch`) | `refs/heads/<name>` |
| Remote branch | cloud (Phosphor `cloud`) | `refs/remotes/<name>` |
| Local branch that a worktree has | folder (Phosphor `folder`) | `refs/heads/<name>` |
| Worktree without a branch | folder (Phosphor `folder`) | `worktree:<path>`, name "<worktree> (detached)" |

The key of an item stays the same between two loads.

The tags are not items. A missing worktree is not an item.

The icons come from the Phosphor icon font (crate `egui-phosphor`, regular weight).

### Row
A row shows the icon and the name. It shows no path, no state and no check box. A click on
the row selects the item, or clears it.

- A selected row has a background tint and a bar on the left in the color of its column, and
  its icon has that color.
- The tooltip gives the kind of the item, and the folder of a worktree.
- A right-click on a worktree gives "Open folder".

### Selection
- The app keeps the keys of the selected items for each project.
- When a project loads for the first time, the item of the main worktree is selected.
- Each selected item has a column in the graph, in the order of the list. The number of columns
  has a [limit](../limits.md).
- The commits that no selected item contains are gray.

### Labels of the graph
The branch and tag labels of the graph start with the same icons. A tag label has the Phosphor
`tag` icon.

## Examples
Good: `origin/main` is selected. Its column shows the commits of `origin/main`, and the local
commits that are not pushed are gray.

Bad: the list puts the remote branches in a different group from the local branches. The
order is by name only: `main`, then `origin/main`.
