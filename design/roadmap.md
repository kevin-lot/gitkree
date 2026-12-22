# Roadmap

The next steps, in this order. A write of the repository needs a decision record first.

## Branches, search and history
1. **Search with Ctrl+F.** The core part is on the branch `feat/history-search`: the search bar of
   the app is next.
2. **Load the history progressively**, past the maximum number of commits ([limits](limits.md)).

## Later
3. **Clean the merged worktrees**: the app offers to remove the worktrees whose branch is merged
   into the main branch.
4. **Delete tag…** in the menu of a commit.
5. **Stash**: the list of the stashes and their diff. Read only.
6. **Find a deleted worktree** without a change in the `.git` folder ([limits](limits.md)).
7. **Release the app for macOS**: a CI job that makes the [package](architecture.md#packages),
    signed and notarized.

## To discuss first
These items change the role of the app.

- **Amend** the last commit, when it is not pushed.
