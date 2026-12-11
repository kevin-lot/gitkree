# Limits

- The app loads 20 000 commits at most (`MAX_COMMITS` in `crates/gitree/src/app.rs`). More commits need a
  progressive load.
- The color of a lane comes from its index, not from its branch. The simple layout does not
  keep the main branch on the left.
- A change to a file that is not in the index does not refresh the app. The watcher sees only
  the `.git` folder.
- A repository can have 64 worktrees at most, because `wt_mask` is a `u64`.
- The dialog "Add repository…" blocks the UI (synchronous `rfd`).
- The branch tree compares each pair of local branches (n² ahead and behind counts). With many
  branches, a load takes more time.
