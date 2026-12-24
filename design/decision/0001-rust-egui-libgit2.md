# 0001. A native Rust app with egui and a static libgit2
- Date: 2026-12-08
- Status: accepted

## Context
The git clients show one repository at a time, and they show the worktrees badly. The user works
on many projects, often with more than one worktree each. The user needs one window that shows
all the projects, their worktrees, and which commits each worktree contains. The app must run
on macOS and Linux.

## Decision

### Language and UI
Rust with egui/eframe. egui is an immediate mode UI, so the graph view draws only the visible
rows with a `Painter`, and it stays fast on large histories.

### Git access
`git2` with `vendored-libgit2` and without the network features. The app reads the repositories
directly, without a `git` process, and the binary needs no OpenSSL or system libgit2.

### Threads
A worker thread does all the git I/O and the watching. The UI shows the last snapshot.

## Other options
- Electron or Tauri with a web UI: more memory, and a web graph view needs more work to stay
  fast on large histories.
- Calls to the `git` command: easy, but slow to parse on large histories, and it needs git on
  the system.
- gitoxide (`gix`): pure Rust. libgit2 has a more mature worktree and revwalk API.

## Consequences
- The UI never does git I/O. New git work goes in `crates/gitkree-core` and runs on the worker.
- The app cannot fetch or push. It only reads the local repositories.
- Each OS makes its own package.
