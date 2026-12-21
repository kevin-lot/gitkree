# 0009. Switch any worktree, and create a worktree
- Date: 2026-12-21
- Status: accepted

## Context
[0003](0003-switch-the-main-worktree.md) lets the app switch the main worktree only. The sidebar
shows each worktree as a slot that holds one branch ([worktree slots](../feature/worktree-slots.md)),
but the user could not put a branch in a linked worktree, or make a new worktree, without a
terminal.

## Decision

### Switch a worktree
- A free branch dropped on a slot switches this worktree to it, as `git switch` in its folder. The
  main slot too: it is the same switch as a double-click.
- The rules of 0003 stay, for each worktree: the checkout is safe and refuses to lose a change, a
  merge or a rebase in progress refuses the switch, and so do a sparse checkout and a filter driver.
- A branch that an other worktree has is refused: the main worktree counts too.
- A remote branch gives its local branch, as in 0003.

### Create a worktree
- A free branch dropped on the space under the slots, or "New worktree" in its menu, creates a
  linked worktree for it, as `git worktree add`.
- The folder is next to the project: `<parent>/.worktrees/<project>-<branch>`, and a `/` of the
  branch becomes `-`. The worktree has the name of its folder. The app makes `.worktrees` when it
  is missing.
- It is refused when a worktree has the branch, when the folder exists, or for a sparse checkout or
  a filter driver. A local branch that the app made from a remote branch is deleted then.
- The notification gives the folder.

### The place
`gitkree-core/src/checkout.rs` does the two writes with `git2`, without a `git` process. The worker
runs them, then loads the project again.

## Other options
- Ask for the folder in a dialog: the user keeps one place for all the worktrees, so a fixed rule is
  faster. A dialog can come later.
- Allow a locked branch with `--force`: two worktrees on one branch get files that do not match it
  after the next commit.

## Consequences
- The app writes in each worktree of a project, and creates worktrees. It does not remove them yet:
  "Remove worktree…" needs its own decision.
- 0003 stays for the double-click: this decision widens it to the other worktrees.
