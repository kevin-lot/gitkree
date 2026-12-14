# Limits

What the app does not do, and why.

- The app loads 20 000 commits at most (`MAX_COMMITS` in `crates/gitkree/src/app.rs`).
- The simple layout does not keep the main branch on the left.
- The sidebar has 12 colors: after 12 items, two items can have the same color.
- The app does not find a file that a commit renames and changes when the added files × the deleted
  files of the commit are more than 1 000 000 (`MAX_COMPARED_PAIRS` in
  `crates/gitkree-core/src/changes.rs`). This search takes seconds. Git has the same limit.
- The app does not show the diff of a file of more than 2 MB (`MAX_BYTES` in
  `crates/gitkree-core/src/file_diff.rs`): the comparison stops the worker for some seconds. It shows
  the first 50 000 lines of a diff (`MAX_LINES`), and the first 2000 characters of a line
  (`MAX_LINE_CHARS`): a line that is cut ends with "…".
- A copy from a diff takes only the lines on the screen: egui does not know the lines that it does
  not draw.
- A change to a file of a worktree does not refresh the app before `git add`. The watcher sees
  only the `.git` folder.
- A worktree that is deleted without `git worktree remove` stays in the sidebar until the next
  change in the `.git` folder, for the same reason.
- When the system refuses to watch a `.git` folder (the limit of inotify, some network folders),
  the app writes it on the terminal only. Start the app again to see the changes.
- The app loads 64 worktrees of a repository at most, with the main worktree, and 64 selected
  items at most have a color. A [reach mask](architecture.md#data-model) has one bit for each.
