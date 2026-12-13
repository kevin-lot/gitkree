# Architecture

How gitree is built, and the rules for new code.

## Crates

| Crate | Function |
|---|---|
| `crates/gitree-core` | The model: reads the repositories and calculates the graph. No UI. New git work goes here. |
| `crates/gitree` | The app: the UI, the worker thread and the command line. |

## Modules

| File | Function |
|---|---|
| `gitree/src/main.rs` | Reads the arguments (`--dump`, `--version`, paths) and starts eframe. |
| `gitree-core/src/git.rs` | Loads a repository with `git2`: worktrees, refs, the items of the sidebar, revwalk, and the reach masks. |
| `gitree-core/src/graph.rs` | Calculates the lanes, one time for each load. A change to the lanes comes with a test in this file. |
| `gitree/src/dump.rs` | Writes the model as a text, for `--dump`. |
| `gitree/src/folder_picker.rs` | The dialog "Add repository…". |
| `gitree/src/console.rs` | The only place that writes on the terminal. |
| `gitree/src/worker.rs` | Background thread: loads, `notify` watcher, debounce. Uses channels. |
| `gitree/src/graph_view.rs` | Draws the rows: worktree band, branch labels, graph, tag labels, text. |
| `gitree/src/app.rs` | State, panels, persistence. |
| `gitree/src/icons.rs` | The icon font, and the icon of each kind of item and label. |

## Git access

`git2` reads the repositories directly, without a `git` process. It compiles libgit2
(`vendored-libgit2`) without https and ssh, so the binary needs no OpenSSL and no system libgit2.
The app only reads the local repositories: it cannot fetch or push.

## Threads

The UI thread never does git I/O. It sends requests to the worker and shows the last snapshot
that it received. All the git work runs on the worker.

The dialog "Add repository…" is a future of `rfd`. The UI polls it at each frame, and its waker
asks for a frame when the user answers: no async runtime is necessary.

The worker watches the common `.git` folder, with the refs, `HEAD`, the index and `worktrees/`. It
ignores the `.lock` files. When no new event comes for 300 ms, it loads the repository again.

## Data model

- The revwalk gives the commits in topological order.
- `reach_masks` gives a `u64` for each commit: bit `k` is set when tip `k` can reach the commit.
  One pass in topological order propagates the bits from each tip to the parents.
- The loader uses it for `wt_mask` (the worktrees that contain a commit, in the details).
- The UI uses it for the selected items of the sidebar. It calculates the masks again only when
  the selected items change, or when the repository loads again. This is not git I/O: it reads
  the snapshot.
- An item of the sidebar has a [key](feature/sidebar-items.md#items) that stays the same between
  two loads.
- The graph view draws only the visible rows (`show_rows`).
- eframe saves the projects and the selection, every 30 seconds and when the app stops.

## Packages

- Linux: an RPM and a deb, from signed repositories. See [release.md](release.md).
- macOS: `cargo-packager` makes the `.app`, on a Mac. Its configuration is in
  `[package.metadata.packager]` of `crates/gitree/Cargo.toml`. A release for macOS needs a signed and
  notarized app, or Gatekeeper shows a warning.
- The icon and the menu entry are in [crates/gitree/icons](../crates/gitree/icons/README.md).
- wgpu draws the window: Metal on macOS, Vulkan or GL on Linux.
