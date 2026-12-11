# Usage

## Start the app

```bash
cargo run                         # opens the app with the saved projects
cargo run -- ~/dev/my-repo        # adds a repository when the app starts
cargo run -- --dump ~/dev/my-repo # no UI: writes the worktrees and the graph as text
```

To add a repository, click "Add repository…", or drag a folder into the window. If the
folder is a linked worktree, gitree finds its main repository.

The app saves the projects and the selection when it stops.

## The window

### Sidebar
The sidebar shows each project and the tree of its local branches. Each branch is below the
branch that it moves away from the least, and the default branch (`main` or `master`) is at the
top. A worktree without a branch ("detached HEAD") is in the tree too.

```
main
├─ bonjour                  = main     ~/dev/podkast
├─ feat/meteok-logo         merged     ~/dev/podkast-meteok-logo
└─ test/gh-aw-prompt-file   +1/-1      /tmp/wt-podkast-prompt
```

A branch that a worktree has shows the color of the worktree, a check box for the graph and the
folder of the worktree. Hover the folder to see its full path. Right-click a project or a
worktree, then "Open folder", to open its folder in the file manager.

| Mark | Meaning |
|---|---|
| `= main` | The branch is on the same commit as its parent. |
| `merged` | All the commits of the branch are in its parent. |
| `+2/-3` | 2 commits that the parent does not have, and 3 commits of the parent that the branch does not have. |
| ● | The worktree has changes that are not committed. |
| "locked" | The worktree is locked. |
| "missing" | The folder of the worktree does not exist. |

### Graph
The graph shows the history in topological order. A merge is a hollow circle.

On the left of the lanes, a label shows the branches of each commit: blue for a local branch,
gray for a remote branch (`origin/…`). The branch labels are aligned on the left and have the same
width (180 px): a long name ends with "…". When a commit has more than one branch, the row shows the first branch (a local one if
possible), and on its right a label `+N` with the number of the other branches. Put the mouse on
the row to see all the branches in a column.

On the right of the lanes, discreet gray-beige labels show the tags, before the message, in the same way:
the first tag and a label `+N`. The tag labels are narrower (100 px). Put the mouse on the row to see all the tags in a column.

A ring around a commit marks the HEAD of a selected worktree.

Each selected worktree has a colored column on the left of the graph. The bar covers all the
commits that its HEAD can reach. A dot marks its HEAD. The commits that no selected worktree
contains are gray. When no worktree is selected, all the commits are gray.

### Details
Select a commit to see its full message, its author and its parents. Click a parent to go to
it. "Worktrees" lists the worktrees whose HEAD contains the commit. Hover a worktree to see its
folder.

### Refresh
The app refreshes when the refs, HEAD, the index or the worktrees change. A change to a file
that is not in the index does not refresh the app: click "⟳ Refresh".
