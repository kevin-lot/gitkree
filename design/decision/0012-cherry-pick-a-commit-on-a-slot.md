# 0012. Cherry-pick a commit dropped on a slot, and rebase a slot dropped on a slot
- Date: 2026-12-21
- Status: accepted

## Context
The design of the [worktree slots](../feature/worktree-slots.md) has two drops on a slot that write
the repository: a commit of the graph, and a different slot. Before, the user ran
`git cherry-pick` in a terminal, or opened "Rebase onto…" and searched the branch in its list.

## Decision

### A commit dropped on a slot
- A commit of the graph can be dragged onto a slot that has a branch. The commit is applied on the
  branch, as `git cherry-pick`. No confirmation: the notification gives the old commit of the
  branch, and the reflog keeps it.
- The new commit is made in memory, with the code of the rebase
  ([0005](0005-rebase-a-branch-in-memory.md)): it keeps the author and the message, and the
  committer is the user of the repository. The branch and its files change only when it applies.
- It is refused, and nothing changes, when:
  - the branch has the commit or its changes already;
  - the commit is a merge, or has no parent: the user chooses the parent with git;
  - it has a conflict;
  - the worktree of the branch has changes that are not committed, an operation in progress, a
    sparse checkout or a filter driver;
  - `commit.gpgsign` is on: libgit2 does not sign.
- A slot without a branch does not accept a commit.

### A slot dropped on a slot
- The branch of a slot can be dragged onto a different slot. It opens the rebase dialog of 0005 for
  the dragged branch, with the branch of the other slot chosen. The user confirms there.
- A drop on the main slot is the same as "Rebase on main" ([0011](0011-land-a-branch-in-main.md)).

### The drag
- One payload for all the drags of the sidebar and of the graph: a branch, a commit or a slot, with
  its project. A slot of another project, or a slot that cannot take the thing, does not light up.
- The rows of the graph sense a drag: a drag of a commit row no longer scrolls the graph.

### The place
`gitkree-core/src/pick.rs` does the cherry-pick with `git2`, without a `git` process, with the
`pick` and `finish` steps of `rebase.rs`. The worker runs it, then loads the project again.

## Other options
- A confirmation dialog for the cherry-pick: it adds one commit, and the notification gives the
  commit to go back to.
- The mainline choice for a merge commit: rare, and git asks for it with `-m`.
- A cherry-pick with a conflict left in the worktree, as git does: the user would finish it in a
  terminal. The rebase of 0005 refuses a conflict too.

## Consequences
- The app writes a new commit on a branch. Its committer is the user of the repository, and it is not
  signed.
- The four writes of the worktree slots are done.
