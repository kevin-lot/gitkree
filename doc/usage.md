# Usage

## Start the app

```bash
cargo run                         # opens the app with the saved projects
cargo run -- ~/dev/my-repo        # adds a repository when the app starts
cargo run -- --dump ~/dev/my-repo # no UI: writes the worktrees and the graph as text
```

To add a repository, click "Add repository…", or drag a folder into the window. If the
folder is a linked worktree, gitree finds its main repository.

The app saves the projects and the selection at intervals, and when it stops.

## The window

### Sidebar
The sidebar shows each project and a list of its branches and worktrees, sorted by name. An
icon tells what each item is:

| Icon | Item |
|---|---|
| branch | A local branch. |
| cloud | A remote branch, such as `origin/main`. |
| folder | A worktree: a local branch that a worktree has, or a worktree without a branch ("detached"). |

Click an item to select it and see its commits in the graph, and click it again to clear it. A
selected item has a background and a bar in the color of its column, and its icon has that
color. Hover a worktree to see its folder. Right-click a project or a worktree, then
"Open folder", to open its folder in the file manager.

### Graph
The graph shows the history in topological order. A merge is a hollow circle.

On the left of the lanes, a label shows the branches of each commit: blue for a local branch,
gray for a remote branch (`origin/…`). Each label starts with the icon of its kind, as in the
sidebar, and a tag label with a tag icon. The branch labels are aligned on the left and have the same
width (180 px): a long name ends with "…". When a commit has more than one branch, the row shows the first branch (a local one if
possible), and on its right a label `+N` with the number of the other branches. Put the mouse on
the row to see all the branches in a column.

On the right of the lanes, discreet gray-beige labels show the tags, before the message, in the same way:
the first tag and a label `+N`. The tag labels are narrower (100 px). Put the mouse on the row to see all the tags in a column.

A ring around a commit marks the commit of a selected item.

Each selected item has a colored column on the left of the graph. The bar covers all the commits
that the item can reach. A dot marks the commit of the item. The commits that no selected item
contains are gray. When no item is selected, all the commits are gray. The number of
columns has a [limit](../design/limits.md).

### Details
Select a commit to see its full message, its author and its parents. Click a parent to go to
it. "Worktrees" lists the worktrees whose HEAD contains the commit. Hover a worktree to see its
folder.

### Refresh
The app refreshes when the refs, HEAD, the index or the worktrees change. A change to a file
in a working folder does not refresh the app before git writes it to the index. To load the
projects again, click "⟳ Refresh".
