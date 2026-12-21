# Roadmap

The next steps, in this order. A write of the repository needs a decision record first.

## Worktrees and index
The rule "a worktree has one branch, and a branch is in one worktree" surprises the user: the app
must show it. The design is in [worktree slots](feature/worktree-slots.md).

1. **Stage and unstage.** A button stages or unstages one file, or all the files of the list. With
   the soft reset ([0007](decision/0007-reset-a-branch-soft.md)), it replaces `mixed`: unstage all.

## Worktree slots: the writes
Items 2 and 3 share one decision record.

2. **Worktree slots, stage 2.** A branch dropped on a slot switches this worktree. A branch dropped
   on the empty space creates a worktree, as `git worktree add`. The path by default is
   `~/Documents/dev/.worktrees/<project>-<branch>`.
3. **Remove worktree…** in the menu of a slot, after a confirmation. It is refused when the
   worktree has changes that are not committed, or when it is locked. "Prune" removes the
   worktrees whose folder does not exist.
4. **Worktree slots, stage 3.** "Rebase on main", "Land in main", a commit dropped on a slot
   (cherry-pick), and a slot dropped on a slot (rebase).

## Branches, search and history
5. **Delete branch…**. It is refused for a branch that a worktree has. A confirmation comes first
   when the branch is not merged.
6. **Search with Ctrl+F.** The core part is on the branch `feat/history-search`: the search bar of
   the app is next.
7. **Load the history progressively**, past the maximum number of commits ([limits](limits.md)).

## Later
8. **Clean the merged worktrees**: the app offers to remove the worktrees whose branch is merged
   into the main branch.
9. **Create tag… and Delete tag…** in the menu of a commit.
10. **Revert** of a commit, in memory, as the rebase
    ([0005](decision/0005-rebase-a-branch-in-memory.md)).
11. **Copy id** in the menu of a commit.
12. **Stash**: the list of the stashes and their diff. Read only.
13. **Find a deleted worktree** without a change in the `.git` folder ([limits](limits.md)).
14. **Release the app for macOS**: a CI job that makes the [package](architecture.md#packages),
    signed and notarized.

## To discuss first
These items change the role of the app.

- **Fetch and push.** libgit2 has no https and no ssh here, and the app runs no `git` process: it
  needs an architecture decision.
- **Commit.** After item 1, the app writes the index, but it makes no commit.
