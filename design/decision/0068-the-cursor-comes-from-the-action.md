# 0068. The cursor comes from the action
- Date: 2026-12-27
- Status: accepted

## Context
Each file chose the cursor of its rows, apart from what a click did. The two could differ: the title of the open project
and a worktree without a commit had a finger, but a click did nothing.

## Decision
`Zone` (`zone.rs`) is a part of the screen that the app draws itself. It has the action of its click, and tells if the
user can drag it. The cursor, the background under the pointer and the start of the drag come from these two.

| Click | Drag | Cursor |
|---|---|---|
| Yes | Yes or no | Finger |
| No | Yes | Open hand, then a closed hand during the drag |
| No | No | Arrow |

## Other options
- A test of the state of the project next to its cursor: the next row has the same error.

## Consequences
- New code does not choose a cursor. Without an action, it gives `None`, and the finger goes away.
- The buttons of egui always have an action, and keep the finger of the theme. A line that changes a size keeps its
  arrows.
