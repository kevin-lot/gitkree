# gitree

gitree shows the git history of more than one project in one window, with their worktrees.

- **Sidebar**: each project and its local branches, remote branches and worktrees, sorted by
  name, each with an icon.
- **Graph**: the history with its lanes, merges, branches and tags.
- **Columns**: one colored column for each selected branch or worktree shows the commits that it
  contains. The other commits are gray.
- **Details**: the full message, the author, the parents, and the worktrees that contain the
  commit.
- **Automatic refresh** when the refs, HEAD, the index or the worktrees change.

It is a native app in Rust (egui and a static libgit2), for macOS and Linux. It only reads the
local repositories: it does not fetch or push.

## Install

You need Rust 1.100 or later ([mise](https://mise.jdx.dev) installs it: `mise install`) and a C compiler (`gcc` on Linux, `xcode-select --install` on
macOS).

```bash
mise run install
```

On Linux, it also adds gitree and its icon to the app menu. Without mise, run the script of the
task from the root of the repository: `./mise-tasks/install`.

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

It checks the format, the coding rules, clippy, the tests, the shell scripts and the workflows.

## Documentation

The docs are listed in [doc/DOC.md](doc/DOC.md).

## License

MIT.
