# 0057. One gesture for each action
- Date: 2026-12-24
- Status: accepted

## Context
The actions had two ways: a drag, and a right-click menu. The menus were long, and the rare actions had icons that
showed at all times.

## Decision
- **A drag** acts on a branch, a worktree or `origin`, and creates something at a commit. The screen tells the result
  before the drop.
- **The menu of the graph** changes the commits of a branch, and has nothing else. The sidebar has no menu.
- **A click on a text** does the other actions, such as `↑ 2` or "prune".
- The buttons of a drag show where the drag starts: over the graph for a commit, under the remote branches for the
  others.
- A place that cannot accept the drop shows the reason, or does not light up.
- `main` is first in the menu of a commit, and the other branches have a submenu: the actions of `main` keep their
  place.
- A drop can be a mistake: it opens a dialog when it deletes something or when it needs a name.

## Other options
- Keep the menu entries too: two ways to do one thing.
- A drag of a commit in the graph to move it: the lanes make the place of the drop difficult to see.
- The branch of the main worktree first in the menu: it changes with a switch.

## Consequences
- A new action gets one of these gestures, but not two.
- These actions need a mouse or a touchpad.
