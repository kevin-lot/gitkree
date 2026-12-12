# Limits

- The app loads 20 000 commits at most for each repository (`MAX_COMMITS` in
  `crates/gitree/src/app.rs`). More commits need a progressive load. `--dump` loads 50 commits at
  most.
- The color of a lane comes from its index, not from its branch. The simple layout does not
  keep the main branch on the left.
- A change to a file in a working folder does not refresh the app before git writes it to the
  index. The watcher sees only the `.git` folder.
- The app reads 64 worktrees at most for each repository, with the main worktree, because
  `wt_mask` is a `u64`. It ignores the others.
- The dialog "Add repository…" blocks the UI (synchronous `rfd`).
- 64 selected items at most have a column, because a reach mask is a `u64`. They are the first
  ones in the order of the list.
