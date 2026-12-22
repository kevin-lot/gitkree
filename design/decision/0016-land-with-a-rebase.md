# 0016. Land a branch with a rebase, and remove the button "Land in main"
- Date: 2026-12-22
- Status: accepted

## Context
The card of a linked worktree had two buttons, "Rebase on main" and "Land in main"
([0011](0011-land-a-branch-in-main.md)). "Rebase onto…" ([0005](0005-rebase-a-branch-in-memory.md))
does the same two things, for all the branches. Two ways to do one thing made the cards heavy.

## Decision
- The two buttons go away, with the code of the landing (`land.rs`).
- To put `feat/cart` on `main`: "Rebase onto…" of `feat/cart`, then `main`.
- To move `main` forward to `feat/cart`: "Rebase onto…" of `main`, then `feat/cart`. When `main` has no
  commit of its own, no commit is written again: this is a fast-forward.
- A rebase that is only a fast-forward is also possible when `commit.gpgsign` is on, and without a
  `user.name`: there is no new commit.

## Other options
- Keep "Land in main" only: one more button on each card, for one case of the rebase.
- Refuse the rebase of `main` when it has commits of its own, as the landing did: the dialog gives
  their number before the user confirms, and this rebase is correct for a different branch.

## Consequences
- There is one way to move a branch onto a different one: the rebase and its confirmation.
- The app does not stop the rebase of `main` when `main` has commits of its own. The dialog tells it.
