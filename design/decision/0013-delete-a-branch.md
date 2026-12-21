# 0013. Delete a local branch, with a confirmation for its own commits
- Date: 2026-12-21
- Status: accepted

## Context
A branch that is landed in `main`, or that is not useful, stays on the shelf of the sidebar. Before,
the user ran `git branch -d` in a terminal. The [worktree slots](../feature/worktree-slots.md) make
more branches, and "Remove worktree…" keeps the branch of the worktree.

## Decision

### The deletion
- "Delete branch" is the last item of the menu of a local branch, in the sidebar and on its label in
  the graph. It deletes the branch and its settings, such as its upstream, as `git branch -d`.
- A branch whose commits are all in the HEAD of the main worktree, or in its upstream, is deleted at
  once. The notification gives its last commit, and the command that brings it back:
  `git branch <name> <commit>`.
- A branch with commits that are not in these two places asks for a confirmation first, with their
  number, as `git branch -D`. The confirmation is for the last commit that the dialog showed: when
  the branch moved since, nothing changes.
- A remote branch is not deleted: that is a push.

### The refusals
Nothing changes when:

- a worktree has the branch, the main one or a linked one: switch it or remove the worktree first;
- it is the HEAD of a bare repository;
- a rebase or a bisect of the branch is in progress.

### The place
`gitkree-core/src/delete.rs` does the deletion with `git2` (`Branch::delete`), without a `git`
process. The worker runs it, then loads the project again. The worker answers with the refusal
"not merged", and the app opens the confirmation then: the UI does no git read.

## Other options
- A confirmation for all the deletions: a merged branch loses nothing, and the notification gives the
  command to bring it back.
- Compare to all the branches, as `git branch -d` compares to the upstream and to HEAD: a branch that
  only an other feature branch has would be lost when that branch goes too.
- Delete the remote branch too: the app does not push.

## Consequences
- The app deletes local branches. A branch with commits of its own needs a confirmation.
- The reflog of a deleted branch goes with it: the notification gives its last commit.
