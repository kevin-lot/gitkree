# 0060. One type for each concept
- Date: 2026-12-24
- Status: accepted

## Context
The same concept had several types: three enums for the data that loads, three for the actions on a project. A new
action was in four places.

## Decision
A concept gets a type only when it has data **and** a behaviour.

- `Loaded` (`loaded.rs`): the data of the worker. It loads, it has an error, or it is ready.
- `Planned` (`planned.rs`): what a dialog waits for before the user can confirm.
- `Projects` (`projects.rs`): the list of the projects. A snapshot is in an `Rc`: a panel has its own reference during
  its frame, and the project stays in the list.
- `ProjectAction` (`action.rs`): what the user does on a project, from all the panels. `GitkreeApp::run` does it.
- `Offer` (`drag.rs`): what a drop does: a label, a color, and the action or the reason of the refusal.
- `Report` (`report.rs`): what an action did, with its undo.

Some things look the same, but have no common behaviour. They stay apart: the `Refusal` enums, the functions of
`report.rs` and of `git_command.rs`, and two lines that are the same in some places.

## Other options
- Take the snapshot out of the list during a frame: a new return can lose the project.
- A callback for each action: the panels borrow the app during the drawing.

## Consequences
- The UI does not change a snapshot: the worker sends a new one.
- A new action is a case of `ProjectAction` and its line in `run`.
