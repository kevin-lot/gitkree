# Usage

![The window of gitree](capture.png)

## Start the app

```bash
cargo run                         # opens the app with the saved projects
cargo run -- ~/dev/my-repo        # adds a repository when the app starts
cargo run -- --dump ~/dev/my-repo # no UI: writes the worktrees and the graph as text
```

To add a repository, click « Ajouter un dépôt… », or drag a folder into the window. If the
folder is a linked worktree, gitree finds its main repository.

The app saves the projects and the selection when it stops.

## The window

### Sidebar
The sidebar shows each project and its worktrees (the main one and the linked ones). For each
worktree:

| Mark | Meaning |
|---|---|
| Branch name | The branch of the worktree, or « HEAD détachée ». |
| ● | The worktree has changes that are not committed. |
| `+2/-3` | The worktree is 2 commits ahead of the main worktree and 3 commits behind. |
| « verrouillé » | The worktree is locked. |
| « introuvable » | The folder of the worktree does not exist. |

### Graph
The graph shows the history in topological order. A merge is a hollow circle. Labels show the
worktrees, the branches and the tags.

Each selected worktree has a colored column on the left of the graph. The bar covers all the
commits that its HEAD can reach. A dot marks its HEAD. « Atténuer hors sélection » makes gray
the commits that no selected worktree contains.

### Details
Select a commit to see its full message, its author and its parents. Click a parent to go to
it. « Présent dans » lists the worktrees that contain the commit.

### Refresh
The app refreshes when the refs, HEAD, the index or the worktrees change. A change to a file
that is not in the index does not refresh the app: click « ⟳ Rafraîchir ».
