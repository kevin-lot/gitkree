# Roadmap

The next steps, in this order. A new kind of write in the repository needs a decision record first.

1. **Search with Ctrl+F** in the history.
2. **Load the history progressively**, past the maximum number of commits ([limits](limits.md)).

## Later
- **Clean the merged worktrees**: the app offers to remove the worktrees whose branch is merged into the main branch.
- **Delete tag…** in the menu of a commit.
- **Stash**: the list of the stashes and their diff. Read only.
- **Find a deleted worktree** without a change in the `.git` folder ([limits](limits.md)).
- **Release the app for macOS**: a CI job that makes the `.app` with `cargo-packager`, signed and notarized. Without
  this, Gatekeeper shows a warning.
