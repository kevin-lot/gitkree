# Roadmap

The next steps, in this order. A write of the repository needs a decision record first.

## Branches, search and history
1. **Delete branch…**. It is refused for a branch that a worktree has. A confirmation comes first
   when the branch is not merged.
2. **Search with Ctrl+F.** The core part is on the branch `feat/history-search`: the search bar of
   the app is next.
3. **Load the history progressively**, past the maximum number of commits ([limits](limits.md)).

## Later
4. **Clean the merged worktrees**: the app offers to remove the worktrees whose branch is merged
   into the main branch.
5. **Create tag… and Delete tag…** in the menu of a commit.
6. **Revert** of a commit, in memory, as the rebase
    ([0005](decision/0005-rebase-a-branch-in-memory.md)).
7. **Copy id** in the menu of a commit.
8. **Stash**: the list of the stashes and their diff. Read only.
9. **Find a deleted worktree** without a change in the `.git` folder ([limits](limits.md)).
10. **Release the app for macOS**: a CI job that makes the [package](architecture.md#packages),
    signed and notarized.

## To discuss first
These items change the role of the app.

- **Fetch and push.** libgit2 has no https and no ssh here, and the app runs no `git` process: it
  needs an architecture decision.
- **Commit.** The app writes the index ([0008](decision/0008-stage-and-unstage.md)), but it makes
  no commit.
