# Usage

![The window of gitree](capture.png)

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
The sidebar shows each project and its worktrees (the main one and the linked ones). Hover a
worktree to see its folder. For each worktree:

| Mark | Meaning |
|---|---|
| Branch name | The branch of the worktree, or "detached HEAD". |
| ● | The worktree has changes that are not committed. |
| `+2/-3` | The worktree is 2 commits ahead of the main worktree and 3 commits behind. |
| "locked" | The worktree is locked. |
| "missing" | The folder of the worktree does not exist. |

### Graph
The graph shows the history in topological order. A merge is a hollow circle.

On the left of the lanes, labels show the branches and the tags of each commit: blue for a local
branch, gray for a remote branch (`origin/…`), brown for a tag. After the lanes, a label in the
color of a worktree marks its HEAD, before the message.

Each selected worktree has a colored column on the left of the graph. The bar covers all the
commits that its HEAD can reach. A dot marks its HEAD. "Dim other commits" makes gray
the commits that no selected worktree contains.

### Details
Select a commit to see its full message, its author and its parents. Click a parent to go to
it. "Worktrees" lists the worktrees whose HEAD contains the commit. Hover a worktree to see its
folder.

### Refresh
The app refreshes when the refs, HEAD, the index or the worktrees change. A change to a file
that is not in the index does not refresh the app: click "⟳ Refresh".
