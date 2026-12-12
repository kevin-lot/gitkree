# Architecture

## Crates

| Crate | Function |
|---|---|
| `crates/gitree-core` | The model: reads the repositories and calculates the graph. No UI. |
| `crates/gitree` | The app: the UI, the worker thread and the command line. |

New git work goes in `gitree-core` and runs on the worker.

The app only reads the local repositories. It cannot fetch or push: `git2` has no network
features.

## Modules

| File | Function |
|---|---|
| `gitree/src/main.rs` | Reads the arguments (`--dump`, paths) and starts eframe. |
| `gitree-core/src/git.rs` | Loads a repository with `git2`: worktrees, refs, the items of the sidebar, revwalk, and the reach masks. |
| `gitree-core/src/graph.rs` | Calculates the lanes, one time for each load. A change to the lanes comes with a test in this file. |
| `gitree/src/worker.rs` | Background thread: loads, `notify` watcher, debounce. Uses channels. |
| `gitree/src/graph_view.rs` | Draws the rows: the columns of the selected items, branch labels, graph, tag labels, text. |
| `gitree/src/app.rs` | State, panels, persistence. |
| `gitree/src/icons.rs` | The icons of the sidebar and of the labels, and their font. |

## Threads

The UI thread never does git I/O. It sends requests to the worker and shows the last snapshot
that it received.

The worker watches all of the common `.git` folder, with the refs, `HEAD`, the index and
`worktrees/`. It ignores the `.lock` files. When 300 ms pass without a new event, it loads the
repository again.

## Data model

- The revwalk gives the commits in topological order.
- `reach_masks` gives a `u64` for each commit: bit `k` is set when tip `k` can reach the commit.
  One pass in topological order propagates the bits from each tip to the parents.
- The loader uses it for `wt_mask` (the worktrees that contain a commit, in the details).
- The UI uses it for the selected items of the sidebar. It calculates the masks again only when
  the selected items change, or when the repository loads again. This is not git I/O: it reads
  the snapshot.
- An item has a [key](feature/sidebar-items.md#items) that stays the same between two loads. The
  selection keeps these keys.
- The graph view draws only the visible rows (`show_rows`).
- eframe saves the projects, the active project and the selection, at intervals and when the app
  stops.
