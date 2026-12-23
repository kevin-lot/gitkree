# gitkree

gitkree shows the git history of more than one project in one window, with their worktrees.

- **Sidebar**: the open project in one frame, with a section for each worktree and its branch, then one for
  its other local branches and one for each remote.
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
- **Fetch**: a button next to the name of the project fetches all the remotes, with the `git` program.
- **Pull**: a click on `↓ 5` fetches, then moves the branch forward, or asks to confirm a rebase.
- **Push**: a click on `↑ 2` pushes the branch. After a rebase of pushed commits, it asks to confirm a
  force push.
- **Delete a remote branch**: a drop of a branch of `origin` or of a different remote deletes it, after you type its name.
- **Switch**: a double-click on a branch switches the main worktree to it. Drag a branch on a
  worktree to switch this worktree. Drag the name of a linked
  worktree onto "remove worktree" to remove it.
- **Drag a branch**: onto a different branch to rebase it, or to move it forward when it has no commit
  of its own. Buttons in the sidebar create a branch or a worktree from it, rename it, set its upstream, or
  delete it.
- **Drag commits**: onto a local branch to cherry-pick them, or onto a button to start a branch or a
  worktree there.
- **Clean the history**: a right-click on a commit moves it, changes its message, reverts it, resets the
  branch to it or creates a tag. Select several commits to squash them. The notification has an "undo".
- **Automatic refresh** when the refs, HEAD, the index, the worktrees or their files change.

It is a native app in Rust (egui and a static libgit2), for macOS and Linux. It reads the local
repositories, switches the branch of a worktree, creates and removes worktrees, changes the settings
of a branch or of `origin`, rebases a branch, changes its commits, creates tags, commits, fetches the remotes, pulls and pushes, and
deletes a branch of a remote.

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

It runs clippy and the tests. Hardening checks the format, the coding rules, the shell scripts
and the workflows.

## Documentation

The docs are listed in [doc/DOC.md](doc/DOC.md).

## License

MIT. The app contains the font [Inter](crates/gitkree/fonts/README.md), under the SIL Open Font License 1.1.
