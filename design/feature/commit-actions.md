# Actions on the commits
- Date: 2026-12-24
- Status: accepted

## Context
The user prepares a branch before its pull request: the order of the commits, their number and their messages.

## Feature

### Selection
| Gesture on a commit | Result |
|---|---|
| Click | Selects this commit only. |
| Ctrl+click (Cmd on macOS) | Adds the commit to the selection, or takes it away. |
| Shift+click | Selects the commits between the two, by the first parents. |
| Right-click on a different commit | Selects this commit only, then opens the menu. |

### Menu of one commit
The menu has the actions of each checked out branch that has the commit. The actions of `main` are first, and each other
branch has a submenu. A branch that is alone has no submenu. An action that is not possible does not show.

| Action | Shows when | Result |
|---|---|---|
| Move up | The commit has a commit after it. | The commit goes after its child. |
| Move down | Its parent is not the first commit, and is not a merge. | The commit goes before its parent. |
| Reset to here… | The commit is not the last one. | The [soft reset](branches.md#reset). |
| Revert… | The commit is not a merge. | A new commit does the opposite, at the end of the branch. |

A move has a dialog only when a remote has the commits, for the warning.

### Several commits
- The panel on the right shows their titles, the files that they change together, and one diff. The commits must follow
  each other.
- "Squash N commits…" makes one commit of them. The dialog has their messages, the oldest first.

### Cherry-pick
Commits dropped on a local branch are applied on it, the oldest first, also when no worktree has it. All of them
apply, or none.

### Tags
`origin` has the tags, and the local ones are [a copy](../decision/0071-the-tags-are-the-ones-of-origin.md). During the
drag of one commit, two buttons show over the graph:

- "new tag" asks for the name, and creates the tag on `origin`, then here. The tag is lightweight. A name that `origin`
  has at a different commit is refused.
- "delete tag" shows only when the commit has a tag. The user types the name of the tag, then clicks "Delete on origin".
  Enter does not delete. With more than one tag, the dialog gives their names: the typed one goes away.

When `origin` refuses, or without the network, nothing changes. The notification of a deletion gives the command that
brings the tag back. A project without `origin` has only local tags.

### Refusals
Nothing changes when:
- a commit has a conflict: a cherry-pick and a revert can [start anyway](conflicts.md). For a move or a squash, the
  notification gives the commit and the files;
- the two commits of a move change the same lines;
- the worktree has changes that are not committed;
- the branch moved after the click;
- `commit.gpgsign` is on, and git cannot sign a new commit.

### Undo
The notification of a rebase, of a cherry-pick, of a reset, of an amend and of the actions of the menu has the button
"undo". It puts the branch back at its old commit. It is refused when the branch moved in the meantime, or when its
worktree has changes. The undo of a reset or of an amend keeps the files, and stages the changes again.

## Examples
Good: the user selects "login form" and "fix the login form", and squashes them. `feat/login` has one commit less, and
its files are the same. "undo" brings the two commits back.

Bad: the menu of a commit shows "Move up" for `fix/typo`, a branch that no worktree has. The user does not see which
files the move changes.
