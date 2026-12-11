# gitree

A desktop app that shows the git history of more than one project, with their worktrees.
Rust, egui/eframe and libgit2. The design is in [design/DESIGN.md](design/DESIGN.md).

- Run `cargo test` and `cargo clippy` before you say that a change is done.
- The UI never does git I/O: `worker.rs` loads the data, `app.rs` shows the last snapshot.
- A change to the lanes comes with a test in `graph.rs`.
- The UI text is in French. The code, the comments and the docs are in English.

@.memory/MEMORY.md
