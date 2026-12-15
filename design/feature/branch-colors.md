# Branch colors
- Date: 2026-12-15
- Status: accepted

## Context
The user selected branches and worktrees in the sidebar to color their commits in the graph. The
other commits were pale gray. To see where the branches leave the main branch, the user had to
select each one.

## Feature
The graph has no selection: the colors come from the branches. A click on an item of the sidebar
shows its last commit.

### Color of a commit
- A commit of the main branch (the [main lane](main-lane.md)) is gray, in the color of the weak
  text of the theme.
- Another commit has the color of its closest branch: the first branch that we meet when we go up
  from the commit along the first parents.
  - The commits that two branches share have the color of the branch that stops lower.
  - The commits that a branch has in more have its color.
  - When two branches are at the same distance, the first one of the sidebar gives the color.
- A commit that no branch reaches along the first parents, such as the side of a merge whose branch
  is deleted, is gray.
- The color of a branch comes from its name: a branch keeps its color between two loads. The
  colors are less bright than the text. There are 12 colors: see the [limits](../limits.md).

### Lines and rings
- A line goes from a commit to its parent, and it has the color of the commit. A line that joins the
  lane of another line takes the color of this lane: the line of the main branch stays gray.
- A ring marks the last commit of each worktree, in the color of this commit.
- The uncommitted changes of a worktree have the color of its last commit.

### Sidebar
- The icon and the name of an item have the color of its last commit. An item on the main branch
  has the colors of the text.
- So two items on the same commit, such as `feat/x` and `origin/feat/x`, have the same color.
- A click on an item selects its last commit in the details, and scrolls the graph to it. The item
  of another project activates this project.
- A double-click on a branch switches the main worktree to it: see [branch switch](branch-switch.md).

## Examples
Good: `feat-b` has 2 commits more than `feat-a`, and `feat-a` has 1 commit on `main`. The 2 commits of
`feat-b` have the color of `feat-b`. The commit of `feat-a` has the color of `feat-a`. `main` is gray.

Bad: the commit of `feat-a` has the color of `feat-b`, because `feat-b` is the newest branch.
