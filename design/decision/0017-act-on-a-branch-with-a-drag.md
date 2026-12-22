# 0017. Act on a branch with a drag and drop
- Date: 2026-12-22
- Status: accepted

## Context
The actions on a branch had two ways: a drag onto a card, and a right-click menu. The drag did not show
what a drop does before the drop. A new worktree had a fixed folder
([0009](0009-switch-and-add-a-worktree.md)), and a branch without commits of its own was deleted without a
question ([0013](0013-delete-a-branch.md)).

## Decision

### The places of a drop
- The name of a worktree: "Switch". The name of a branch: "Rebase onto", also for a branch of `origin`.
  The text shows on each place that accepts the drop, from the start of the drag.
- Three zones over the graph: "New branch", "New worktree" and "Delete branch". A zone that cannot accept
  the branch is off, and gives the reason.
- Only a branch and a commit can be dragged. A worktree cannot: its removal has a button.

### One way for each action
"Rebase onto…" and "Delete branch" leave the right-click menu. The dialog of the rebase has no list of
branches any more: the drop gives the branch.

### The folder of a new worktree
- A dialog asks for the name of the folder. It is the name of the branch at first, with `-` in place of `/`.
- The parent is `<parent of the project>/.worktrees/<project>`. An option changes `.worktrees` to a
  different folder, for all the projects.
- This replaces "The folder is next to the project" of 0009. The worktrees that exist do not move.

### The confirmation of a deletion
Each deletion asks for a confirmation: a drop can be a mistake. The dialog tells how many commits are lost,
or that no commit is lost. It opens at the drop, and Enter confirms only when it shows this text. This
replaces "is deleted at once" of 0013. Its refusals stay.

## Other options
- Keep the menu entries too: two ways to do one thing, and a longer menu.
- Ask for the full path of a worktree: it is the same parent each time.

## Consequences
- A new action on a branch gets a place of a drop, or an entry in the menu, but not the two.
- The rebase and the deletion need a mouse, and start from the sidebar: the labels of the graph cannot be
  dragged.
