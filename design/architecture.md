# Architecture

`gitkree-core` is the model, without a UI: new git work goes there. `gitkree` is the app: the UI and the worker.
`gitkree-exit` names the early exits. The first line of each file tells its role.

## Git access

libgit2 (`git2`) reads and writes the repositories. It has no https and no ssh, so the binary needs no OpenSSL. The
`git` program runs only for the network and for the commit, in `git_program.rs`
([0052](decision/0052-run-git-for-the-network-and-the-commit.md)).

## Threads

The UI thread never does git I/O. It sends requests to the worker, and shows the last snapshot that it received.

- The worker does all the git work, then loads the project again. It reads the files of a commit and a diff without the
  wait of a load.
- A fetch, a push or a commit can take minutes: the worker starts a thread for it, and this thread sends the result to
  the worker. A pull fetches in such a thread, then the worker moves the branch.
- The worker watches the common `.git` folder, without the `.lock` files. When no new event comes for 300 ms, it loads
  the repository again.
- Nothing watches the files of the worktrees. The worker reads the ones of the active project every 5 seconds, when the
  window has the focus ([refresh](feature/commit.md#refresh)).
- The dialog of the system that chooses a folder is a future of `rfd`. The UI polls it at each frame: no async runtime
  is necessary.

## Errors

The error types use `thiserror`. The error of a `Result` is never a `String` or a `Box<dyn Error>`.

| Type | What it tells |
|---|---|
| `OpenError`, `LoadError` (`git.rs`) | Why a repository cannot open or load. |
| `FilesError` (`changes.rs`), `DiffError` (`file_diff.rs`) | Why the changed files or a diff cannot be read. |
| `SwitchError` (`checkout.rs`) | Why the switch of a branch is refused. |
| `Refusal`, in the file of each action | Why this action is refused. |
| `branch_move::Refusal` | Why a branch does not move, for all the actions that move one. |
| `WriteError` (`settings.rs`) | Why a setting is not written. |
| `RunError` (`git_program.rs`) | Why the `git` program gives no result. |
| `SpawnError` (`worker.rs`) | Why the worker thread does not start. |
| `CommandError` (`main.rs`) | Why the program stops with a failure. |

- The message of a variant contains the message of its cause. Show an error with `{error}`, not with its chain of
  sources: the cause would show two times.
- `#[from]` is only for an error type of this project. For the others, write `.map_err(…)`: the line tells what failed.
- For a `git2::Error`, the message uses `message()`: its `Display` adds the codes of libgit2.

## Data model

- The revwalk gives the commits in topological order: one pass is sufficient to go from the tips to the parents.
- A reach mask is a `u64` for each commit: bit `k` is set when tip `k` can reach the commit. So a project shows 64
  worktrees at most.
- The `owner` of a commit is the closest branch above it, along the first parents. It gives the color of the commit
  ([colors](feature/graph.md#colors)).
- The layout keeps the main branch in lane 0 ([main lane](feature/graph.md#main-lane)). Each row of uncommitted changes
  has its own lane, down to the last commit of its worktree.
- An item of the sidebar has a key that stays the same between two loads.
- The graph view draws only the visible rows.
- eframe saves the projects, the active project and the sizes, every 30 seconds and when the app stops.
