# Limits

What the app does not do, and why.

- The app loads 20 000 commits at most (`MAX_COMMITS` in `crates/gitree/src/app.rs`).
- The color of a lane comes from its index, not from its branch. The simple layout does not
  keep the main branch on the left.
- A change to a file does not refresh the app before it is in the index: the worker watches
  only the `.git` folder ([architecture](architecture.md#threads)).
- The app loads 64 worktrees at most for each repository, because `wt_mask` is a `u64`. It
  ignores the others.
- The dialog "Add repository…" blocks the UI (synchronous `rfd`).
- Only the first 64 selected items have a column, because a reach mask is a `u64`.
