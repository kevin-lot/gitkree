# Worktree slots
- Date: 2026-12-21
- Status: draft

## Context
git has two rules that the user does not see: a worktree has one branch at a time, or none
(detached), and a branch is in one worktree only. A commit in one worktree moves its branch: a
second worktree on the same branch would have files that no longer match it, so git refuses it.

The git tools show the worktrees as a list of folders. The user finds the rules only when git
refuses a checkout. The sidebar of gitkree has the same problem: a worktree is a row with a folder
icon, among the branches ([sidebar items](sidebar-items.md)).

The user also wants to move work between the main worktree and the other worktrees: bring a commit
from one to the other, rebase one on the other.

## Feature
A branch is an object. A worktree is a slot that holds one object. An object cannot be in two
slots: the rule of git becomes visible, and needs no text.

### Model
| Thing | Shows as |
|---|---|
| Linked worktree | A slot: a section with the name of its folder, then its branch. |
| Main worktree | The first slot, with the title "main worktree". |
| Branch of a worktree | The object in the slot, with a dot in the color of the branch. |
| Worktree without a branch | An object "detached at <short id>", in the warning color. |
| Local branch in no worktree | An object on the shelf: it can go into a slot. |
| Local branch in a worktree | Only in its slot, not on the shelf. |
| Remote branch | A row in the section of its remote, under the shelf. |

### Slot
- The header gives the name of the folder, or "main worktree". The tooltip gives the full path.
- The object gives the branch, the number of the changes, and the distance of the branch to its
  upstream ([sidebar items](sidebar-items.md)). The tooltip gives the distance to the branch of the
  main worktree.
- The title of a linked worktree can be dragged: the red button "remove worktree" then shows under the remote branches
  ([0036](../decision/0036-remove-a-worktree-with-a-drag.md)). A drop opens the confirmation of the removal
  ([0010](../decision/0010-remove-a-worktree.md)). The title of the main worktree cannot be dragged.
- "prune 2" is on the right of the title "main worktree" when the folders of two worktrees are missing. A
  click forgets these worktrees.
- A click on a slot shows its last commit, as a click on a row does today.
- A double-click on an object on the shelf switches the main worktree, as today
  ([branch switch](branch-switch.md)).

### Drag and drop
The screen tells the result before the drop ([0017](../decision/0017-act-on-a-branch-with-a-drag.md)):

- The name of the action shows on the right of each place that accepts the drop, in the place of the
  counts: "switch" in green, "rebase onto" in purple, "cherry-pick" in blue.
- The place under the pointer has a background in this color. No place has a dashed line.
- The row that the user drags shows "dragged", and its name follows the pointer.
- Buttons show under the remote branches during the drag of a branch
  ([0021](../decision/0021-the-look-of-the-app.md)), and over the graph during the drag of one commit
  ([0034](../decision/0034-put-the-buttons-of-a-commit-over-the-graph.md)). A button that is off is
  gray. With the pointer on it, the reason is under the name that follows the pointer. "rename" and "set upstream" are
  always gray: they only open a dialog.

| Drag | Drop on | Result | Git |
|---|---|---|---|
| A branch that no worktree has | The title of a worktree | The worktree switches to the branch. | `git switch` in this worktree |
| A local branch | The name of a different branch, also of a remote | The [rebase](branch-rebase.md) dialog. | `git rebase` |
| A branch | "new branch" | A dialog for the name. The new branch starts at the last commit of the branch. | `git branch` |
| A branch that no worktree has | "new worktree" | A dialog for the name of the folder. | `git worktree add` |
| A local branch that no worktree has | "delete branch" | A confirmation. | `git branch -D` |
| A branch of a remote | "delete branch" | The [confirmation](branch-delete-on-remote.md) with the name of the branch. | `git push <remote> --delete` |
| A local branch | "rename" | The [rename](branch-rename.md) dialog. | `git branch --move` |
| A local branch | "set upstream" | The [upstream](branch-upstream.md) dialog. | `git branch --set-upstream-to` |
| The title of a linked worktree | "remove worktree" | The confirmation of the removal. | `git worktree remove` |
| The title "origin branches" | "edit url" | The dialog of the [URL](remote-origin.md). | `git remote set-url` |
| Commits of the graph | A local branch that does not have them | They are applied on the branch, the oldest first. | `git cherry-pick` |
| One commit of the graph | "new branch", over the graph | A dialog for the name, empty. | `git branch` |
| One commit of the graph | "new worktree", over the graph | A dialog for the name of a new branch, empty. The folder gets this name. | `git worktree add -b` |
| One commit of the graph | "new tag", over the graph | The dialog of the [tag](tag-create.md). | `git tag` |

A remote branch counts as its local branch: when a worktree has `feat/cart`, `origin/feat/cart` cannot go
into a worktree.

### Safety
- An action that changes the files of a worktree is refused when this worktree has changes that
  are not committed. The message names the files.
- A cherry-pick or a rebase is done in memory, as the rebase of
  [0005](../decision/0005-rebase-a-branch-in-memory.md). A conflict refuses it, and nothing
  changes.
- A detached slot accepts a branch: its commits stay in the reflog.

### Stages
Each stage is a pull request. A write needs a decision record first.

1. The slots and the shelf, read only. The drops are not possible yet. Done.
2. Drop a branch on a slot, and on the empty space: the switch in any worktree, and
   `git worktree add` ([0009](../decision/0009-switch-and-add-a-worktree.md)). Done: the zone of
   the empty space shows only during a drag, and the branches that are checked out cannot be dragged.
   Remove a worktree, and prune in the menu of the title of a slot
   ([0010](../decision/0010-remove-a-worktree.md)). Done.
3. "Rebase on main" and "Land in main" ([0011](../decision/0011-land-a-branch-in-main.md)). Done,
   then replaced by the rebase ([0016](../decision/0016-land-with-a-rebase.md)).
4. The drop of a commit on a slot, and the drop of a slot on a slot
   ([0012](../decision/0012-cherry-pick-a-commit-on-a-slot.md)). Done: a slot lights up only
   when it accepts the drop.
5. The places and the zones of a drag, and the options
   ([0017](../decision/0017-act-on-a-branch-with-a-drag.md)). Done: they replace the empty space of stage 2.

## Examples
Good: the user drags `fix/file-click` from the shelf to "new worktree", and presses Enter. A new slot
`fix-file-click` appears with this branch, and `fix/file-click` is not on the shelf any more.

Good: the user drags a commit of `main` onto the branch `feat/history-search`. The commit is
applied on `feat/history-search`, and the files of this worktree follow.

Bad: the user drags `main`, and the name of the worktree `gitkree-search` shows "switch". `main` is in
the main worktree. A second checkout of `main` would get files that do not match it after the next
commit.

Bad: each worktree has a red icon at all times. The user looks at a thing that they almost never use.
