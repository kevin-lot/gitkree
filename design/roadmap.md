# Roadmap

The next steps, in this order. A write of the repository needs a decision record first.

## Worktree slots: the writes
The rule "a worktree has one branch, and a branch is in one worktree" surprises the user: the app
must show it. The design is in [worktree slots](feature/worktree-slots.md).

Items 1 and 2 share one decision record.

1. **Worktree slots, stage 2.** A branch dropped on a slot switches this worktree. A branch dropped
   on the empty space creates a worktree, as `git worktree add`. The path by default is
   `~/Documents/dev/.worktrees/<project>-<branch>`.
2. **Remove worktree…** in the menu of a slot, after a confirmation. It is refused when the
   worktree has changes that are not committed, or when it is locked. "Prune" removes the
   worktrees whose folder does not exist.
3. **Worktree slots, stage 3.** "Rebase on main", "Land in main", a commit dropped on a slot
   (cherry-pick), and a slot dropped on a slot (rebase).

## Branches, search and history
4. **Delete branch…**. It is refused for a branch that a worktree has. A confirmation comes first
   when the branch is not merged.
5. **Search with Ctrl+F.** The core part is on the branch `feat/history-search`: the search bar of
   the app is next.
6. **Load the history progressively**, past the maximum number of commits ([limits](limits.md)).

## Later
7. **Clean the merged worktrees**: the app offers to remove the worktrees whose branch is merged
   into the main branch.
8. **Create tag… and Delete tag…** in the menu of a commit.
9. **Revert** of a commit, in memory, as the rebase
    ([0005](decision/0005-rebase-a-branch-in-memory.md)).
10. **Copy id** in the menu of a commit.
11. **Stash**: the list of the stashes and their diff. Read only.
12. **Find a deleted worktree** without a change in the `.git` folder ([limits](limits.md)).
13. **Release the app for macOS**: a CI job that makes the [package](architecture.md#packages),
    signed and notarized.

## To discuss first
These items change the role of the app.

- **Fetch and push.** libgit2 has no https and no ssh here, and the app runs no `git` process: it
  needs an architecture decision.
- **Commit.** The app writes the index ([0008](decision/0008-stage-and-unstage.md)), but it makes
  no commit.
