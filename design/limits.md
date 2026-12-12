# Limits

What the app does not do, and why.

- The app loads 20 000 commits at most (`MAX_COMMITS` in `crates/gitree/src/app.rs`).
- The color of a lane comes from its index, not from its branch. The simple layout does not
  keep the main branch on the left.
- A change to a file of a worktree does not refresh the app before `git add`. The watcher sees
  only the `.git` folder.
- The app loads 64 worktrees of a repository at most, with the main worktree, and 64 selected
  items at most have a column. A [reach mask](architecture.md#data-model) has one bit for each.
- The dialog "Add repository…" blocks the UI (synchronous `rfd`).
