# 0010. Remove a worktree, and prune the missing ones
- Date: 2026-12-21
- Status: accepted

## Context
[0009](0009-switch-and-add-a-worktree.md) lets the app create worktrees, but not remove them. The
user had to run `git worktree remove` in a terminal. A worktree whose folder was deleted by hand
has no slot, so the app did not show it, and git kept its data.

## Decision

### Remove a worktree
- "Remove worktree…" is in the menu of the title of a linked slot. A dialog asks for a
  confirmation, with the folder and the branch that stays.
- The app deletes the folder and the data of the worktree in the `.git` folder, as
  `git worktree remove`. The branch stays.
- It is refused, and nothing changes, when the worktree has changes that are not committed (the new
  files too), when it is locked, or when the folder is not a linked worktree of the project. The
  main worktree cannot be removed.
- It is refused when the worktree has an initialized submodule, as `git worktree remove` does: the
  app does not see the changes and the commits of a submodule.
- There is no `--force`: the app never deletes a change that is not committed.

### Prune
- When linked worktrees have no folder, the tooltip of the title of a slot gives their number, and
  its menu has "Prune N missing worktrees".
- It forgets these worktrees, as `git worktree prune`, with no confirmation: it deletes no file. A
  locked worktree stays.

### The place
`gitkree-core/src/worktree.rs` does the two writes with `git2` (`Worktree::prune`), without a `git`
process. The worker runs them, then loads the project again.

## Other options
- A `--force` choice in the dialog: a click could lose work that is not committed. The user can use
  git for this rare case.
- Delete the branch with the worktree: "Delete branch…" is its own item of the roadmap, with its
  own checks.
- Prune at each load: the app would write without a request of the user.

## Consequences
- The app creates and removes worktrees. A removal never loses a change that is not committed.
- The check of the changes and the deletion are two steps: a file written between them is lost.
  The time between them is short.
