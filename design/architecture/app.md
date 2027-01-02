# App
- Status: applied

gitkree is a native app in Rust, with egui and a static libgit2. One window shows all the projects, and each
project can have more than one worktree.

| Crate | Role |
|---|---|
| `gitkree-core` | The model, without a UI. New git work goes there. |
| `gitkree` | The app: the UI and [the worker](threads.md). |
| `gitkree-exit` | The names of the early exits. |

- We use egui, because it draws only what the screen shows: the graph and a diff draw only their visible rows,
  so a long history stays fast. Not Electron or Tauri: more memory, and a graph on a web page is slow on a
  long history.
- We use libgit2 through `git2`, compiled in the binary: the app needs no libgit2 and no OpenSSL of the
  system. [git](git.md) tells when the `git` program runs.
- The first line of each file tells its role.
- eframe saves the projects, the open project, the options and the sizes, every 30 seconds and when the app
  stops.
- Linux and macOS each have [their packages](packages.md).
