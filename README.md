# gitree

gitree shows the git history of more than one project in one window, with their worktrees.

![The window of gitree](doc/capture.png)

- **Sidebar**: each project and its worktrees, with the branch, the changes that are not
  committed, and how far each worktree is ahead of or behind the main one.
- **Graph**: the history with its lanes, merges, branches, tags and worktrees.
- **Worktree columns**: one colored column for each selected worktree shows the commits that it
  contains.
- **Details**: the full message, the author, the parents, and the worktrees that contain the
  commit.
- **Automatic refresh** when the refs, HEAD, the index or the worktrees change.

It is a native app in Rust (egui and a static libgit2), for macOS and Linux. It only reads the
local repositories: it does not fetch or push. The UI is in French.

## Install

You need Rust 1.100 or later ([mise](https://mise.jdx.dev) installs it: `mise install`) and a C compiler (`gcc` on Linux, `xcode-select --install` on
macOS).

```bash
cargo install --locked --path crates/gitree
```

## Run

```bash
gitree                         # opens the saved projects
gitree ~/dev/my-repo           # adds a repository
gitree --dump ~/dev/my-repo    # no UI: writes the worktrees and the graph as text
```

You can also drag a folder into the window.

## Develop

```bash
mise run check
```

It formats the code, runs clippy and the tests, and checks the shell scripts.

## Documentation

The docs are listed in [doc/DOC.md](doc/DOC.md).

## License

MIT.
