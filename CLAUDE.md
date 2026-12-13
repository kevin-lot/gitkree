# gitree

A desktop app that shows the git history of more than one project, with their worktrees.
Rust, egui/eframe and libgit2. The design docs are listed in
[design/INDEX.md](design/INDEX.md).

- After a change, run `mise run hardening:fix-code`, then `mise run local:check`.
- `crates/gitree-core` reads the repositories and calculates the graph. It has no UI.
  `crates/gitree` is the app: the UI and the worker thread.
- The UI never does git I/O: the worker loads the data, the UI shows the last snapshot.
- A change to the lanes comes with a test in `crates/gitree-core/src/graph.rs`.
- The UI text, the code, the comments and the docs are in English.

@.memory/MEMORY.md
