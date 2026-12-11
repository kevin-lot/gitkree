# Branch tree
- Date: 2026-12-12
- Status: replaced by [sidebar-items](sidebar-items.md)

## Context
In git, all the worktrees share the branches of the repository. Each worktree has one branch at a
time, or no branch (detached HEAD). A flat list of worktrees does not show how the branches
depend on each other. Git does not record where a branch starts.

## Feature
The sidebar shows a tree of the local branches for each project.

### Nodes
- Each local branch is a node.
- A worktree that has a branch shows on the node of its branch.
- A worktree without a branch (detached or missing) is a node. It cannot have children.
- The remote branches are not in the tree.

### Root
The root is `main`, else `master`, else the branch of the main worktree, else the first branch.

### Parent
For each node, the app counts the commits that it has and that the other node does not have
(ahead), and the reverse (behind). The parent is the node with the smallest ahead count.

| Case | Rule |
|---|---|
| Tie | The root wins, then the smallest behind count, then the first node. |
| The node is in the root (ahead 0) | The parent is the root: "merged". |
| The node is in another branch (ahead 0) | That branch is not the parent: it was made from this node. |
| No common history | The parent is the root, with no relation. |
| Two nodes choose each other | The second one goes below the root. |

### Row
A row shows the tree lines, the name, the relation to the parent, and for a worktree its color,
its check box, its state and its folder.

| Relation | Text |
|---|---|
| Same commit | `= <parent>` |
| All commits in the parent | `merged` |
| Diverged | `+<ahead>` or `+<ahead>/-<behind>` |

## Examples
Good: `feature` has 2 commits on `main`, and `fix` has 1 commit on `feature`.

```
main
└─ feature   +2
   └─ fix    +1
```

Bad: `feature` goes below `fix`, because `feature` has 0 commits that `fix` does not have.
The rule "a node in another branch is not its child" prevents this tree.

```
main
└─ fix       +3
   └─ feature   merged
```
