# Gestures
- Status: applied

Each action on a repository has one gesture of the mouse, and a new action gets one of these:

| Gesture | For |
|---|---|
| A drag | A branch, a worktree, a stash, `origin`, or something to create at a commit. |
| The menu of the graph | The commits of a branch, and nothing else. |
| A click on a text or a button | The other actions, such as `↑ 2` or "prune". |

- Not a menu entry too: two ways to do one thing. The sidebar has no menu.
- The screen tells the result of a drag before the drop. A drop can be a mistake: it opens a dialog when it
  deletes something or when it needs a name.
- A place that cannot accept the drop shows the reason, or does not light up.
- The buttons of a drag show where the drag starts: over the graph for a commit, under the remote branches for
  the others.
- `main` is first in the menu of a commit, and the other branches have a submenu: the actions of `main` keep
  their place. Not the branch of the main worktree first: it changes with a switch.
- Not a drag of a commit in the graph to move it: the lanes make the place of the drop difficult to see.
- So these actions need a mouse or a touchpad.

`ProjectAction` (`action.rs`) is what the user does on a project, from all the panels, and `GitkreeApp::run`
does it. A new action is a case of `ProjectAction` and its line in `run`. Not a callback for each action: the
panels borrow the app during the drawing. `Offer` (`drag.rs`) is what a drop does: a label, a color, and the
action or the reason of the refusal.

## The cursor comes from the action

`Zone` (`zone.rs`) is a part of the screen that the app draws itself. It has the action of its click, and
tells if the user can drag it. The cursor, the background under the pointer and the start of the drag come
from these two, so the cursor cannot promise a click that does nothing.

| Click | Drag | Cursor |
|---|---|---|
| Yes | Yes or no | Finger |
| No | Yes | Open hand, then a closed hand during the drag |
| No | No | Arrow |

New code does not choose a cursor: without an action, it gives `None`. The buttons of egui always have an
action, and take the finger from the theme. A line that changes a size has its own arrows.
