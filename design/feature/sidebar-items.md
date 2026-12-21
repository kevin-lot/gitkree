# Sidebar items
- Date: 2026-12-21
- Status: accepted

## Context
The user wants to see the history of any branch in the graph, also of a remote branch such as
`origin/main`, and not only of a worktree. A tree of the branches gave too much information for
now. A flat list hid that a worktree has one branch, and that a branch is in one worktree.

## Feature
The sidebar shows, for each project, the worktrees, then the local branches, then the remote
branches.

### Items
The sidebar of a project has three parts. Each part keeps the order by name (case does not
count). The [worktree slots](worktree-slots.md) give the reason of this layout.

| Part | Items | Icon |
|---|---|---|
| Worktrees | A card for each worktree whose folder exists, the main one first: its folder, its changes, its branch. | folder (Phosphor `folder`) in the title, branch in the card |
| Branches | Each local branch. A branch that a worktree has gets a lock and "in <worktree>". | branch (Phosphor `git-branch`), lock (Phosphor `lock`) |
| Remote | Each remote branch. | cloud (Phosphor `cloud`) |

A worktree without a branch shows "detached at <short id>", with the Phosphor `warning` icon in the
warning color. The tags are not items. A missing worktree has no card.

The icons come from the Phosphor icon font (crate `egui-phosphor`, regular weight).

### Row
A row shows the icon and the name. A local branch with an upstream also shows its distance to it:
see [branch divergence](branch-divergence.md). The branch of a linked worktree shows its distance to
the branch of the main worktree, such as "↑1 ↓2 main". The icon and the name have the color of the
branch of the item: see [branch colors](branch-colors.md). A click on the row shows the last commit
of the item.
- The tooltip gives the kind of the item, the folder of a worktree, and the distance.
- A right-click on a local branch gives ["Rebase onto…"](branch-rebase.md),
  ["Rename…"](branch-rename.md) and ["Set upstream…"](branch-upstream.md). The other rows have no menu.
- The folder of the project opens from the [footer](footer.md).

### Labels of the graph
The branch and tag labels of the graph start with the same icons. A tag label has the Phosphor
`tag` icon.

## Examples
Good: the card of the worktree `gitkree-search` shows `feat/history-search` and "↑1 ↓2 main". In
the branches, `feat/history-search` has a lock and "in gitkree-search".

Bad: the branches of the worktrees are only in the cards. The user does not see that a branch on
the list cannot go to a second worktree.
