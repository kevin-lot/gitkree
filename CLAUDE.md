# gitkree

A desktop app that shows the git history of more than one project, with their worktrees.
Rust, egui/eframe and libgit2. The design docs are listed in
[design/INDEX.md](design/INDEX.md).

- After a change, run `mise run hardening:fix-code`, then `mise run local:check`.
- `crates/gitkree-core` reads the repositories and calculates the graph. It has no UI.
  `crates/gitkree` is the app: the UI and the worker thread.
- Each `?` follows `.or_error()` or `.or_none()` (`gitkree-exit`): the reader of one line knows
  what leaves the function. Keep a `match` when a case does something different.
- The UI never does git I/O: the worker loads the data, the UI shows the last snapshot.
- A change to the lanes comes with a test in `crates/gitkree-core/src/graph.rs`.
- The UI text, the code, the comments and the docs are in English.

@.memory/MEMORY.md
