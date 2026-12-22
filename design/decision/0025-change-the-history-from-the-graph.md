# 0025. Change the history from the graph
- Date: 2026-12-22
- Status: accepted

## Context
The user prepares a branch before its pull request: they put the commits in order, join them and write their
messages again. It needed `git rebase --interactive` in a terminal. A revert and a tag needed a terminal too.

The menus also had two places: a right-click in the sidebar, and a right-click in the graph. Some of their actions
were the same as the ones of a drag ([0017](0017-act-on-a-branch-with-a-drag.md)).

## Decision

### One gesture for each place
- The sidebar has no menu. A branch acts with a drag. The words "prune", "edit url", "add origin" and
  "remove" do the other actions.
- The graph has one menu, for the [selected commits](../feature/commit-actions.md). It has no action that a drag does.
- The menu has a block for each checked out branch that has the commit. An impossible action does not show.

### Write the commits again
- Move, squash and edit message use the steps of the rebase ([0005](0005-rebase-a-branch-in-memory.md)): the new
  commits in memory, the lock of the branch, the checkout, then the move of the branch.
- A conflict changes nothing. A move is also refused when the final files are not the same.
- A branch with a merge after the commit, a worktree with changes, and `commit.gpgsign` are refused.
- A dialog warns when a remote has the commits.

### Undo
- The notification of an action on the history has the button "undo". It puts the branch back at its old commit.
- The undo is refused when the branch moved after the action, or when the worktree has changes.
- The undo of a soft reset is a soft reset: the staged files stay.

### Tags
- A tag is lightweight. The push of a tag uses the `git` program, as the push of a branch
  ([0019](0019-push-a-branch.md)).

### Cherry-pick
- The drop of commits is on the row of a local branch only, also when no worktree has it. It replaces the drop on the
  name of a worktree ([0012](0012-cherry-pick-a-commit-on-a-slot.md)).
- Several commits are applied in their order. All of them apply, or none.

## Other options
- The commands on the rows of the graph: they hide the messages, and the user refused them.
- A drag of a commit in the graph to move it: the lanes make the place of the drop difficult to see.
- A hard or a mixed reset: a hard reset loses files, and the soft one does the work.
- A name for the new branch of a commit: the app cannot know it, so the field is empty.
- Annotated tags: they need a message and can need a signature.

## Consequences
- A new action on a commit goes in `commit_menu.rs`. It does not go in the sidebar.
- A new action that moves a branch gives the "undo" of its notification.
