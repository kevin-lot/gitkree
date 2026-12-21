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

The tags are not items. A missing worktree is not an item.

The icons come from the Phosphor icon font (crate `egui-phosphor`, regular weight).

### Row
A row shows the icon and the name. A local branch with an upstream also shows its distance to it:
see [branch divergence](branch-divergence.md). A row shows no path and no check box. The icon and the
name have the color of the branch of the item: see [branch colors](branch-colors.md). A click on
the row shows the last commit of the item.
- The tooltip gives the kind of the item, and the folder of a worktree.
- A right-click on a local branch gives ["Rebase onto…"](branch-rebase.md),
  ["Rename…"](branch-rename.md) and ["Set upstream…"](branch-upstream.md). The other rows have no menu.
- The folder of the project opens from the [footer](footer.md).

### Labels of the graph
The branch and tag labels of the graph start with the same icons. A tag label has the Phosphor
`tag` icon.

## Examples
Good: the list shows `main`, then `origin/main`, with the same color when they are on the same
commit.

Bad: the list puts the remote branches in a different group from the local branches. The
order is by name only: `main`, then `origin/main`.
