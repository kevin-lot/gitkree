# Limits

What the app does not do, and why.

- The app loads 100 000 commits of a project at most, or the [number in the options](feature/window.md#commits): 20 000
  or 1 000 000 (`HistoryLimit`). libgit2 reads all the history to sort it, so a lower number is only a little faster.
- A load of 1 000 000 commits takes about 10 seconds, after each change of the project. The worker does nothing else in
  this time. In the graph, the rows after 280 000 can be 1 or 2 pixels out of place: egui has positions of 32 bits.
- The branches have 12 colors: with more branches, two of them can have the same color.
- The app does not find a file that a commit renames and changes when the added files × the deleted
  files of the commit are more than 1 000 000 (`MAX_COMPARED_PAIRS` in
  `crates/gitkree-core/src/changes.rs`). This search takes seconds. Git has the same limit.
- The app does not show the diff of a file of more than 2 MB (`MAX_BYTES` in
  `crates/gitkree-core/src/file_diff.rs`): the comparison stops the worker for some seconds. It shows
  the first 50 000 lines of a diff (`MAX_LINES`), and the first 2000 characters of a line
  (`MAX_LINE_CHARS`): a line that is cut ends with "…".
- A moved block of a diff is gray only when its two places are in the same file. A line that is deleted in more than 64
  places (`MAX_PLACES` in `crates/gitkree-core/src/moved_lines.rs`) is moved only with the lines around it, and a line of
  more than 2000 bytes is never moved.
- A copy from a diff takes only the lines on the screen: egui does not know the lines that it does
  not draw.
- On Wayland, fingers that touch the touchpad without a move do not stop the content that continues:
  winit does not give this gesture. A click or a move stops it.
- A change to a file of a worktree can take 5 seconds to show (`CHECK_INTERVAL` in
  `crates/gitkree/src/worker.rs`), and it shows only when the window has the focus. The watcher sees
  only the `.git` folder.
- The uncommitted changes of a repository without a commit have no row: there is no commit to link
  them to.
- A worktree that the app cannot read has no row of uncommitted changes, and no error. This is also
  the case of a folder that has no `.git` (`core.worktree`).
- A worktree that is deleted without `git worktree remove` stays in the sidebar until the next
  change in the `.git` folder: the watcher sees only this folder.
- When the system refuses to watch a `.git` folder (the limit of inotify, some network folders),
  the app writes it on the terminal only. Start the app again to see the changes.
- The switch of a branch does not run the git hooks, and does not update the submodules. It is refused
  in a repository with a sparse checkout, or whose `.gitattributes` use a filter of files (Git LFS):
  libgit2 does not know them
  ([0053](decision/0053-write-without-a-loss.md)).
- A commit runs the hooks with the `PATH` of the app, not the one of a terminal: a hook can miss a tool.
  The app cannot stop a hook that does not end.
- The app loads 64 worktrees of a repository at most, with the main worktree. A
  [reach mask](architecture.md#data-model) has one bit for each.
