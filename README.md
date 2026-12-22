# gitkree

gitkree shows the git history of more than one project in one window, with their worktrees.

- **Sidebar**: each project with a card for each worktree and its branch, then a card for its other
  local branches and a card for its remote branches.
- **Graph**: the history with its lanes (the main branch on the left), merges, branches, tags and time marks ("1 day ago").
- **Colors**: each branch that leaves the main branch has its color, in the graph and in the
  sidebar. The main branch is gray.
- **Details**: the full message, the author, the committer, the co-authors, the parents, the
  changed files, and the worktrees that contain the commit.
- **Uncommitted changes**: a row at the top of the graph for each worktree that has some, with its
  staged and not staged files. A button stages or unstages one file, or all the files of a list.
- **Commit**: a message field under the staged files. Your hooks and your signature apply.
- **Footer**: the active project, the branch of its main worktree, the number of commits and the
  folder.
- **Diff**: a click on a changed file shows its diff in place of the graph, unified or split, with or
  without the whitespace changes, near the changes or for all the file.
- **Keyboard**: ↑/↓ select a commit, ←/→ a file, Enter shows its diff.
- **Ahead/behind**: a local branch shows the commits to push and to pull, as `↑ 2 ↓ 5`.
- **Fetch**: a button next to the name of the project fetches `origin`, with the `git` program.
- **Switch**: a double-click on a branch switches the main worktree to it. Drag a branch on a
  worktree to switch this worktree, or under the worktrees to create one. A right-click removes a
  linked worktree.
- **New branch and reset**: a right-click on a commit creates a branch there, or moves a branch to
  it (soft reset: the files stay).
- **Settings**: a right-click renames a local branch, sets its upstream, or changes the URL of
  `origin`.
- **Delete branch**: a right-click deletes a local branch. A branch with commits of its own asks for
  a confirmation.
- **Rebase**: a right-click rebases a local branch. A conflict changes nothing.
- **Land in main**: a worktree card rebases its branch on `main`, or moves `main` forward to it
  (fast-forward only).
- **Cherry-pick**: drag a commit of the graph onto a worktree to apply it on its branch. Drag a
  worktree onto another one to rebase its branch.
- **Automatic refresh** when the refs, HEAD, the index, the worktrees or their files change.

It is a native app in Rust (egui and a static libgit2), for macOS and Linux. It reads the local
repositories, switches the branch of a worktree, creates and removes worktrees, changes the settings
of a branch or of `origin`, rebases a branch, commits, and fetches `origin`: it does not push.

## Install

Fedora:

```bash
sudo dnf config-manager addrepo --from-repofile=https://kevin-lot.github.io/gitkree/gitkree.repo
sudo dnf install gitkree
```

Debian, Ubuntu:

```bash
sudo curl --fail --location --output /etc/apt/sources.list.d/gitkree.sources --show-error --silent https://kevin-lot.github.io/gitkree/gitkree.sources
sudo apt update
sudo apt install gitkree
```

On macOS, build it from the sources.

## Run

```bash
gitkree                         # opens the saved projects
gitkree ~/dev/my-repo           # adds a repository
gitkree --dump ~/dev/my-repo    # no UI: writes the worktrees and the graph as text
```

You can also drag a folder into the window.

## Develop

```bash
mise run local:check
```

It checks the format, clippy and the tests. Hardening checks the coding rules, the shell scripts
and the workflows.

## Documentation

The docs are listed in [doc/DOC.md](doc/DOC.md).

## License

MIT.
