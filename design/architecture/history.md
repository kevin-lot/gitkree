# History and graph
- Status: applied

A load reads the history of a project one time, and calculates the lanes and the colors. The UI only reads
them.

- The revwalk gives the children before their parents, so one pass goes from the tips to the parents.
- A reach mask is a `u64` for each commit: bit `k` is set when the last commit of worktree `k` can reach the
  commit. So a project shows 64 worktrees at most.
- The `owner` of a commit is the closest branch above it, along the first parents. It gives the
  [color](../feature/graph.md#colors) of the commit.
- The layout keeps the main branch in [lane 0](../feature/graph.md#main-lane). Each row of uncommitted changes
  has its own lane, down to the last commit of its worktree.
- An item of the sidebar has a key that stays the same between two loads: the full name of its branch, or the
  folder of a worktree without a branch.
