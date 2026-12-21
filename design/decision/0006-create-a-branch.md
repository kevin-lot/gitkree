# 0006. Create a branch
- Date: 2026-12-21
- Status: accepted

## Context
The writes of the app were the switch ([0003](0003-switch-the-main-worktree.md)), the settings of the
branches ([0004](0004-write-the-settings-of-the-branches.md)) and the rebase
([0005](0005-rebase-a-branch-in-memory.md)). To start a branch at an old commit, the user had to copy
its id and run `git branch` in a terminal.

## Decision
- The app creates a local branch at a commit, as `git branch <name> <commit>`.
- `settings::apply` writes it, with `Change::Create`: it is a new ref, and no file changes.
- A name that is not valid, or that a branch already has, is refused. An existing branch never moves.
- No worktree changes. The user switches with a double-click, as before.

## Other options
- Create and switch in one step (`git switch -c`): the switch can be refused for many reasons. Two
  steps keep each one simple.
- A field for the name in the menu: a dialog is the form of the other writes.

## Consequences
- This decision adds to 0003, 0004 and 0005: the app writes through `checkout::switch`,
  `settings::apply` and `rebase::apply` only. A new write needs a new decision.
- The new branch has no upstream: "Set upstream…" gives one.
