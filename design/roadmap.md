# Roadmap

The next steps, in this order. A write of the repository needs a decision record first.

## Worktrees and reset
The rule "a worktree has one branch, and a branch is in one worktree" surprises the user: the app
must show it. The design is in [worktree slots](feature/worktree-slots.md).

1. **Worktree slots, stage 1.** The sidebar shows each worktree as a slot that holds its branch,
   and the other branches on a shelf. Read only.
2. **Reset a branch to a commit.** "Reset <branch> to here…" in the menu of a commit, as
   `git reset --soft`: the branch moves, and the index and the files of the worktree stay. The
   difference shows in the staged files. No mode loses a file: there is no `mixed` and no `hard`.
   A branch that no worktree has only moves, as `git branch -f`.
3. **Stage and unstage.** A button stages or unstages one file, or all the files of the list. With
   the soft reset, it replaces `mixed`: unstage all.

## Worktree slots: the writes
Items 4 and 5 share one decision record.

4. **Worktree slots, stage 2.** A branch dropped on a slot switches this worktree. A branch dropped
   on the empty space creates a worktree, as `git worktree add`. The path by default is
   `~/Documents/dev/.worktrees/<project>-<branch>`.
5. **Remove worktree…** in the menu of a slot, after a confirmation. It is refused when the
   worktree has changes that are not committed, or when it is locked. "Prune" removes the
   worktrees whose folder does not exist.
6. **Worktree slots, stage 3.** "Rebase on main", "Land in main", a commit dropped on a slot
   (cherry-pick), and a slot dropped on a slot (rebase).

## Branches, search and history
7. **Delete branch…**. It is refused for a branch that a worktree has. A confirmation comes first
   when the branch is not merged.
8. **Search with Ctrl+F.** The core part is on the branch `feat/history-search`: the search bar of
   the app is next.
9. **Load the history progressively**, past the maximum number of commits ([limits](limits.md)).

## Later
10. **Clean the merged worktrees**: the app offers to remove the worktrees whose branch is merged
    into the main branch.
11. **Create tag… and Delete tag…** in the menu of a commit.
12. **Revert** of a commit, in memory, as the rebase
    ([0005](decision/0005-rebase-a-branch-in-memory.md)).
13. **Copy id** in the menu of a commit.
14. **Stash**: the list of the stashes and their diff. Read only.
15. **Find a deleted worktree** without a change in the `.git` folder ([limits](limits.md)).
16. **Release the app for macOS**: a CI job that makes the [package](architecture.md#packages),
    signed and notarized.

## To discuss first
These items change the role of the app.

- **Fetch and push.** libgit2 has no https and no ssh here, and the app runs no `git` process: it
  needs an architecture decision.
- **Commit.** After item 3, the app writes the index, but it makes no commit.
