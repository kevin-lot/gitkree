# 0011. Land a branch in the main branch, fast-forward only
- Date: 2026-12-21
- Status: replaced by [0016](0016-land-with-a-rebase.md)

## Context
A linked worktree holds the work on one branch. When the work is done, the branch goes into the
branch of the main worktree, usually `main`. Before, the user ran `git merge --ff-only` in a
terminal, after a rebase in the app ([0005](0005-rebase-a-branch-in-memory.md)).

## Decision

### Rebase on main
- A linked slot with a branch has the button "Rebase on <main>". It opens the rebase dialog of
  0005 with the main branch chosen, and its plan. The user confirms there.
- The button is off when the branch has all the commits of the main branch.

### Land in main
- A linked slot with a branch has the button "Land in <main>". It moves the branch of the main
  worktree forward to the branch of the slot, as `git merge --ff-only`. No confirmation: the
  notification gives the old commit, and the reflog keeps it.
- Only a fast-forward. When the main branch has commits that the branch does not have, the button
  is off, and its tooltip asks for "Rebase on <main>" first. The core refuses it too.
- The files of the main worktree follow, with the safe checkout of
  [0003](0003-switch-the-main-worktree.md). It is refused when the main worktree has changes that
  are not committed, an operation in progress, a sparse checkout or a filter driver.
- The main branch is locked during the write. When it moved after the check, nothing changes.
- The branch of the slot stays. "Delete branch…" will remove it.

### The place
`gitkree-core/src/land.rs` does the write with `git2`, without a `git` process. The worker runs it,
then loads the project again.

## Other options
- A merge commit when a fast-forward is not possible: the history gets merges that the rebase of
  0005 cannot replay. A rebase first keeps a linear history.
- A confirmation dialog for the landing: a fast-forward loses no commit, and the reflog undoes it.
- Land in any branch: the main worktree is the place where the user integrates the work.

## Consequences
- The app moves the branch of the main worktree forward. It never writes a merge commit.
- The cherry-pick of a commit dropped on a slot needs its own decision.
