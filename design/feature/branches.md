# Branches
- Date: 2026-12-24
- Status: accepted

## Context
The actions on a branch and on a worktree needed a terminal.

## Feature
Each action gives a [notification](window.md#notifications) with its result, or with the reason of the refusal. A
refusal changes nothing.

### Switch
A double-click on a branch, in the sidebar or on its label in the graph, switches the main worktree. A drop on the title
of a worktree switches this worktree.

| Branch | Result |
|---|---|
| A local branch that no worktree has | The worktree switches to it. |
| A remote branch, `origin/feat/cart` | The worktree switches to `feat/cart`. The switch creates it when it does not exist, with `origin/feat/cart` as its upstream. |
| The branch of another worktree | Refused. The app shows the last commit of this worktree. |

A change that is not committed stays when the branch has the same version of its file. If not, the switch is refused,
and the message names the files.

### Create
- "new branch" creates a branch at the last commit of the dragged branch, or at the dragged commit. No worktree changes.
- "new worktree" creates a worktree for the dragged branch. For a commit, it also creates the branch.
- The options have the pattern of the folder, `../.worktrees/{project}/{branch}` at first. `{branch}` is necessary. A
  path that is not full starts in the folder of the project.
- A name that exists, or that is not valid, is refused.

### Settings
- "rename": the worktrees and the upstream follow the new name. The branch on the remote keeps its name.
- "set upstream": the field starts with `origin/<branch>`, and a list gives the remote branches. The remote branch can
  be missing: `git push` in a terminal creates it. An empty field removes the upstream.

### Rebase
The dialog gives the number of the commits to write again, and a warning for the ones that a remote already has. Enter
does not start the rebase.

| Case | Result |
|---|---|
| All the commits apply | The branch moves, with the files of its worktree. |
| The branch has no commit of its own | The branch moves forward to the other branch. |
| A commit has a conflict | Nothing changes. A dialog gives the commit and the files, and can [start anyway](conflicts.md). |

After a squash merge, the other branch already has the changes of some commits. The rebase skips them, and the dialog
shows their titles with a line through them.

### Reset
"Reset to here…" is in the [menu of a commit](commit-actions.md#menu-of-one-commit). It is a soft reset: the branch
moves, and the files stay. The changes of the old commits are staged. The dialog warns when a remote has the commits.

### Delete
A confirmation gives the number of the commits that are lost, or tells that no commit is lost. The notification gives
the command that brings the branch back. A branch that a worktree has cannot be deleted.

### Remove a worktree
A confirmation gives the folder, and the branch that stays. It is refused when the worktree has changes that are not
committed, when it is locked, or when it has a submodule.

## Examples
Good: `feat/cart` starts from `feat/login`, and `shop` has `feat/login` as a squash merge. The rebase of `feat/cart`
onto `shop` writes only the commits of `feat/cart` again.

Bad: the second commit has a conflict, and the worktree stays with the first commit only.
