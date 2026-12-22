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
| Worktree | A slot: a card with the name of its folder, and its changes that are not committed. |
| Main worktree | The first slot, with an accent border. The other slots compare to it. |
| Branch of a worktree | The object in the slot, with the color of the branch. |
| Worktree without a branch | A dashed object "detached at <short id>", in the warning color. |
| Local branch in no worktree | An object on the shelf: it can go into a slot. |
| Local branch in a worktree | On the shelf too, with a tree and "in <worktree>". It cannot move. |
| Remote branch | A row in a "Remote" group under the shelf, as today. |

### Slot
- The header gives the name of the folder, then "clean" or "<n> changes".
- The object gives the branch, and its distance to the branch of the main worktree: "↑1 ↓2 vs
  main". The main slot shows its distance to its upstream, as the sidebar does today
  ([branch divergence](branch-divergence.md)).
- A slot that is not the main one has two buttons: "Rebase on main" and "Land in main".
- A click on a slot shows its last commit, as a click on a row does today.
- A double-click on an object on the shelf switches the main worktree, as today
  ([branch switch](branch-switch.md)).

### Drag and drop
The pointer tells the result before the drop: a slot that accepts the object has an accent border,
a slot that refuses it shows a lock and the reason.

| Drag | Drop on | Result | Git |
|---|---|---|---|
| A free branch | A slot | The worktree switches to the branch. | `git switch` in this worktree |
| A free branch | The empty space under the slots | A new worktree for the branch. | `git worktree add` |
| A branch that is checked out | Any place | Refused: "<branch> is in <worktree>". | — |
| A commit of the graph | A slot | The commit is applied on the branch of the slot. | `git cherry-pick` |
| A slot | A different slot | The branch of the first slot is rebased onto the branch of the second. | `git rebase` |

"Rebase on main" is a drop of the slot on the main slot. "Land in main" moves the branch of the
main worktree to the branch of the slot when it is a fast-forward (`git merge --ff-only`). When
it is not, the app asks for "Rebase on main" first.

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
   Remove worktree and prune in the menu of the title of a slot
   ([0010](../decision/0010-remove-a-worktree.md)). Done.
3. "Rebase on main" and "Land in main" ([0011](../decision/0011-land-a-branch-in-main.md)). Done:
   the buttons have the name of the main branch, and a button with nothing to do is off.
4. The drop of a commit on a slot, and the drop of a slot on a slot
   ([0012](../decision/0012-cherry-pick-a-commit-on-a-slot.md)). Done: a slot lights up only
   when it accepts the drop.

## Examples
Good: the user drags `fix/file-click` from the shelf to the empty space. A new slot
`gitkree-fix-file-click` appears with this branch. On the shelf, `fix/file-click` now has a tree.

Good: the user drags a commit of `main` onto the slot of `feat/history-search`. The commit is
applied on `feat/history-search`, and the files of this worktree follow.

Bad: the user drags `main` onto the slot of `gitkree-search`. The drop is refused: `main` is in the
main worktree. A second checkout of `main` would get files that do not match it after the next
commit.

Bad: the user clicks "Land in main" when the branch of the slot is two commits behind `main`. The
app must not merge: it asks for "Rebase on main" first.
