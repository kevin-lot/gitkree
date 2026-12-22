# Roadmap

The next steps, in this order. A write of the repository needs a decision record first.

## Branches, search and history
1. **Search with Ctrl+F.** The core part is on the branch `feat/history-search`: the search bar of
   the app is next.
2. **Load the history progressively**, past the maximum number of commits ([limits](limits.md)).

## Later
3. **Clean the merged worktrees**: the app offers to remove the worktrees whose branch is merged
   into the main branch.
4. **Create tag… and Delete tag…** in the menu of a commit.
5. **Revert** of a commit, in memory, as the rebase
    ([0005](decision/0005-rebase-a-branch-in-memory.md)).
6. **Stash**: the list of the stashes and their diff. Read only.
7. **Find a deleted worktree** without a change in the `.git` folder ([limits](limits.md)).
8. **Release the app for macOS**: a CI job that makes the [package](architecture.md#packages),
    signed and notarized.

## To discuss first
These items change the role of the app.

- **Commit**, with the `git` program ([0014](decision/0014-run-git-for-the-network.md)): a message
  field under the list "Staged".
- **Push**, with the `git` program too. To decide: the push after a rebase (`--force-with-lease`).
- **Fast-forward** of a branch to its upstream, after a fetch.
