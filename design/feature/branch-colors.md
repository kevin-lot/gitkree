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
- A local branch and its branch on a remote have the same color, when they have the same name. An
  upstream with a different name has its own color: it can be the branch that this one starts from.
- The color comes from the name of the branch. When two branches would have the same color, the second one takes a
  free one. There are 12 colors: see the [limits](../limits.md).
- A branch can change its color when a branch appears or goes away.

### Lines
- A line goes from a commit to its parent, and it has the color of the commit. A line that joins the
  lane of another line takes the color of this lane: the line of the main branch stays gray.
- The line of an active branch is thick. A branch is active when a worktree has it. Its line is its last commit and
  the first parents, down to the first commit.
- When an active line joins the lane of another line, this lane becomes thick and keeps its color.
- The other lines are thin, such as the line from a merge to its second parent.
- The uncommitted changes of a worktree have the color of its last commit.

### Sidebar
- The dot of an item has the color of its last commit. The dot of an item on the main branch is gray.
- So `feat/x` and `origin/feat/x` have a dot of the same color.
- A click on an item selects its last commit in the details, and scrolls the graph to it. The item
  of another project activates this project.
- A double-click on a branch switches the main worktree to it: see [branch switch](branch-switch.md).

## Examples
Good: `feat-b` has 2 commits more than `feat-a`, and `feat-a` has 1 commit on `main`. The 2 commits of
`feat-b` have the color of `feat-b`. The commit of `feat-a` has the color of `feat-a`. `main` is gray.

Bad: the commit of `feat-a` has the color of `feat-b`, because `feat-b` is the newest branch.
