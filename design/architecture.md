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
| `gitree-core/src/git.rs` | Loads a repository with `git2`: worktrees, refs, revwalk, and the mask `wt_mask`. |
| `gitree-core/src/graph.rs` | Calculates the lanes, one time for each load. It has the tests. |
| `gitree-core/src/tree.rs` | Calculates the branch tree from the ahead and behind counts. It has the tests. |
| `gitree/src/worker.rs` | Background thread: loads, `notify` watcher, debounce. Uses channels. |
| `gitree/src/graph_view.rs` | Draws the rows: worktree band, branch labels, graph, tag labels, text. |
| `gitree/src/app.rs` | State, panels, persistence. |

## Threads

The UI thread never does git I/O. It sends requests to the worker and shows the last snapshot
that it received.

The worker watches the common `.git` folder: refs, `HEAD`, index and `worktrees/`. It collects
the events for 300 ms, then it loads the repository again.

## Data model

- The revwalk gives the commits in topological order.
- `wt_mask` is a `u64` for each commit. Bit `i` is set when worktree `i` can reach the commit.
  One pass in topological order propagates the bits from each HEAD to the parents.
- The graph view draws only the visible rows (`show_rows`).
- eframe saves the projects and the selection.
