# Branch switch
- Date: 2026-12-15
- Status: accepted

## Context
The user reads a branch in gitkree, then wants its files on the disk to test it. The app only showed
the history: a switch needed a terminal.

## Feature
A double-click on a branch switches the main worktree to it: see
[0003](../decision/0003-switch-the-main-worktree.md).

### Where
| Place | Branch |
|---|---|
| Sidebar | The local or remote branch of the item. |
| Graph | The first branch label of the row. A tag label does nothing. |

### Cases
| Branch | Result |
|---|---|
| A local branch that no worktree has | The main worktree switches to it. |
| A remote branch (`origin/feat-x`) | The main worktree switches to `feat-x`. The switch creates `feat-x`, with `origin/feat-x` as its upstream, when it does not exist. |
| The branch of the main worktree | Nothing. |
| The branch of another worktree | Refused. The app selects this worktree and shows its last commit. |
| A worktree without a branch | Nothing. |

- The toolbar shows "Switching to …", then the result: "Switched to …", or the reason of a refusal in
  red. The cross closes the message.
- A change that is not committed stays when the branch has the same version of its file. Otherwise
  the switch is refused, and the message names the files.
- The new branch is selected in the sidebar. The other selected items stay selected.
- The two clicks of a double-click on an item leave its selection as it was.

## Examples
Good: the main worktree is on `main`, and `notes.md` has a change. A double-click on `origin/fix-a`,
which does not change `notes.md`, creates `fix-a`, switches to it, and keeps the change.

Bad: the main worktree is on `main`, and a worktree has `feat-w`. A double-click on `feat-w` puts the
main worktree on `feat-w` too, and a commit in one worktree moves the branch of the other.
