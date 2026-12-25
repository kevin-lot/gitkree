# Conflicts
- Date: 2026-12-25
- Status: accepted

## Context
A rebase, a cherry-pick, a revert or an apply can have a conflict. The user resolves it in their IDE,
and needs the steps around it.

## Feature
A [rebase](branches.md#rebase), also the one of a pull, a [cherry-pick](commit-actions.md#cherry-pick), a
[revert](commit-actions.md) and an [apply](stash.md#actions) look for the conflicts first. Nothing changes when there
is one: a dialog gives the commit and the files. "Rebase anyway", "Cherry-pick anyway", "Revert anyway" or "Apply
anyway" puts the conflicts in the files of the worktree.

The action is only refused, without the dialog, in two cases:
- no worktree has the branch;
- the worktree of the apply has changes that are not committed.

### Panel
The panel takes the place of the [commit form](commit.md#form). It shows also for a rebase, a cherry-pick or a
revert that started in a terminal.

| Part | Content |
|---|---|
| Action | The branch, the other branch of a rebase, and the commit: "Commit 2 of 3". One commit alone has no number. |
| Conflicts | The files to resolve. ⊕ stages a file: it is resolved. |
| "marks left" | The file still has the marks of the conflict. It is a warning: the user can stage the file. |
| Not staged, Staged | The other files, as in the [lists](commit.md#lists). "stage all" leaves the conflicts. |

| Button | Result |
|---|---|
| Continue | The action goes on, to its end or to the next conflict. The button is off with a conflict, or with a changed file that is not staged. |
| Abort | A confirmation. The branch and the files are as before the action. For a cherry-pick, all its commits go away. A new file of the stash that the user changed stays. |

- A stash has no "continue": after the last file, the commit form comes back. The stash stays.
- A resolution without a change drops the commit.
- A revert keeps the message that the user wrote in its dialog.
- At the end, the notification of a rebase, of a cherry-pick or of a revert has an [undo](commit-actions.md#undo).
- During an action, the buttons are off.

### Sidebar and graph
- The row of the worktree has a warning: `2 / 3` for an action on several commits, or the number of
  the files in conflict.
- The row of the graph is "Rebase in progress (2 / 3)", "Cherry-pick in progress (2 / 3)" or "Revert in
  progress". It stays when no file has a change.

### Refusals
| Case | Result |
|---|---|
| "continue" on a rebase with a message to write (`reword`, `squash`) | Refused: "continue it with git". |
| "continue" on an action of a terminal, on a message with a line that starts with `#` | Refused too: git would delete the line. |
| "abort" of a cherry-pick, when the user made a commit during it in a terminal | Refused: git would leave the branch where it is. |
| A merge that started in a terminal | The files can be staged. The user finishes it with git. |

## Examples
Good: the user drags `feat/cart` on `feat/login`. `cart.rs` has a conflict, and they click "Rebase anyway". They correct
`cart.rs` in their IDE, click ⊕, then "Continue".

Bad: "continue" commits a file with `<<<<<<<`, and nothing told it to the user.
