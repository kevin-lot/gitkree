# gitkree

A native app that shows the git history of more than one project in one window, with their worktrees.

- **See**: the graph of each project, its branches and its worktrees with their colors, the commits to push and to
  pull, the changes that are not committed, and the diff of each file.
- **Act**: drag a branch or a commit to switch, rebase, cherry-pick, or create a branch, a worktree or a tag.
- **Prepare a pull request**: stage, commit, amend, move, squash and revert, with an "undo".
- **Work with the remotes**: fetch, pull, push, and delete a branch.

It is written in Rust with egui and libgit2, for Linux and macOS.

The [documentation](doc/DOC.md) tells how to install it and how to use it.

## License

MIT. The app contains the font [Inter](crates/gitkree/fonts/README.md), under the SIL Open Font License 1.1, and
grammars under [their own licenses](crates/gitkree/grammars/LICENSES.md).
