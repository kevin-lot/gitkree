# Roadmap

The next steps, in this order. A write of the repository needs a decision record first.

## Worktrees and reset
The rule "a worktree has one branch, and a branch is in one worktree" surprises the user: the app
must show it.

1. **Worktree slots.** The sidebar shows each worktree as "folder → branch", or "detached" in
   orange. A branch that a worktree has gets a badge with the name of this worktree. Read only.
2. **Refusal with a reason.** A double-click on a branch that a different worktree has tells
   "`feat-x` is in `wt-feat-x`", with two actions: "Go to this worktree" and "Open in new
   worktree…". Read only.
3. **Reset a branch to a commit.** "Reset <branch> to here…" in the menu of a commit, as
   `git reset --soft`: the branch moves, and the index and the files of the worktree stay. The
   difference shows in the staged files. No mode loses a file: there is no `mixed` and no `hard`.
   A branch that no worktree has only moves, as `git branch -f`.
4. **Stage and unstage.** A button stages or unstages one file, or all the files of the list. With
   the soft reset, it replaces `mixed`: unstage all.

## Create and remove worktrees
These two items share one decision record.

5. **Open in new worktree…** on a branch, as `git worktree add <path> <branch>`. The path by
   default is `~/Documents/dev/.worktrees/<project>-<branch>`.
6. **Remove worktree…**, after a confirmation. It is refused when the worktree has changes that are
   not committed, or when it is locked. "Prune" removes the worktrees whose folder does not exist.

## Branches, search and history
7. **Delete branch…**. It is refused for a branch that a worktree has. A confirmation comes first
   when the branch is not merged.
8. **Search with Ctrl+F.** The core part is on the branch `feat/history-search`: the search bar of
   the app is next.
9. **Load the history progressively**, past the maximum number of commits ([limits](limits.md)).

## Later
10. **Clean the merged worktrees**: the app offers to remove the worktrees whose branch is merged
    into the main branch.
11. **Move here**: a branch goes from one worktree to a different one. The first worktree becomes
    detached, or goes to a different branch. It is refused when the first worktree has changes that
    are not committed.
12. **Overview of the worktrees**: one line for each worktree, with its branch, its changes that are
    not committed, ↑↓, and the age of its last commit.
13. **Create tag… and Delete tag…** in the menu of a commit.
14. **Cherry-pick and revert** of a commit, in memory, as the rebase
    ([0005](decision/0005-rebase-a-branch-in-memory.md)).
15. **Copy id** in the menu of a commit.
16. **Stash**: the list of the stashes and their diff. Read only.
17. **Find a deleted worktree** without a change in the `.git` folder ([limits](limits.md)).
18. **Release the app for macOS**: a CI job that makes the [package](architecture.md#packages),
    signed and notarized.

## To discuss first
These items change the role of the app.

- **Fetch and push.** libgit2 has no https and no ssh here, and the app runs no `git` process: it
  needs an architecture decision.
- **Commit.** After item 4, the app writes the index, but it makes no commit.
