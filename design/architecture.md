# Architecture

## Crates

| Crate | Function |
|---|---|
| `crates/gitree-core` | The model: reads the repositories and calculates the graph. No UI. |
| `crates/gitree` | The app: the UI, the worker thread and the command line. |

## Modules

| File | Function |
|---|---|
| `gitree/src/main.rs` | Reads the arguments (`--dump`, paths) and starts eframe. |
| `gitree-core/src/git.rs` | Loads a repository with `git2`: worktrees, refs, the items of the sidebar, revwalk, and the reach masks. |
| `gitree-core/src/graph.rs` | Calculates the lanes, one time for each load. |
| `gitree/src/worker.rs` | Background thread: loads, `notify` watcher, debounce. Uses channels. |
| `gitree/src/graph_view.rs` | Draws the rows: the columns of the selected items, branch labels, graph, tag labels, text. |
| `gitree/src/icons.rs` | The icons, and the font that they come from. |
| `gitree/src/app.rs` | State, panels, persistence. |

## Threads

The UI thread and the worker thread talk through channels: requests to the worker, snapshots to
the UI. [Decision 0001](decision/0001-rust-egui-libgit2.md) gives the rule for the git I/O.

The worker watches the common `.git` folder: refs, `HEAD`, index and `worktrees/`. It collects
the events for 300 ms, then it loads the repository again.

## Data model

- The revwalk gives the commits in topological order.
- `reach_masks` gives a `u64` for each commit: bit `k` is set when tip `k` can reach the commit.
  One pass in topological order propagates the bits from each tip to the parents.
- The loader uses it for `wt_mask` (the worktrees that contain a commit, in the details).
- The UI uses it for the selected items of the sidebar. It calculates the masks again only when
  the selected items change, or when the repository loads again. This is not git I/O: it reads
  the snapshot.
- The selection is a list of item keys. [Sidebar items](feature/sidebar-items.md) gives the key of
  each item.
- The graph view gets its visible rows from `show_rows`.
- eframe saves the projects, the active project and the selection.
