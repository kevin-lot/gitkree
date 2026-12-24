# Roadmap

The next steps. A new kind of write in the repository needs a decision record first.

- **Clean the merged worktrees**: the app offers to remove the worktrees whose branch is merged into the main branch.
- **Delete tag…** in the menu of a commit.
- **Stash**: the list of the stashes and their diff. Read only.
- **Find a deleted worktree** without a change in the `.git` folder ([limits](limits.md)).
- **Release the app for macOS**: a CI job that makes the `.app` with `cargo-packager`, signed and notarized. Without
  this, Gatekeeper shows a warning.
- **Search with Ctrl+F** in the history.
