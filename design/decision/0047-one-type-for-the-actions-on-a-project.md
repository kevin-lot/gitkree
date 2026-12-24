# 0047. One type for the actions on a project
- Date: 2026-12-24
- Status: accepted

## Context
The user acts on a project from the sidebar, from the graph, and with a drag. Three enums had these actions.
`ItemAction` had the 8 of an item of the sidebar. `ProjectAction` had the same 8 with the path of the project, and 4
more. `CommitAction` had the two of the menu of a commit. A new action of the sidebar was in four places: two enums,
the copy from one to the other, and what the app does.

The graph gave three answers: the menu, the double-click on a branch, and the drop of a commit. A drop also had two
types, `Offer` for a row of the sidebar and `Zone` for a button. The two had a label, a color, and what the drop does.

## Decision
- `action.rs` has `ProjectAction`, without the project. The panels give it.
- `GitkreeApp::run` gets the project and the action, and does it. It has the rules for all the panels: a force push and
  the deletion of a branch of a remote wait for the end of a fetch.
- `drag.rs` has `Offer`: a label, a color, and the action or the reason of the refusal. `Offer::accept` gives the action
  after the drop, or shows the reason next to the pointer.
- The graph gives one action.

## Other options
- Keep the project in each action: each part of the sidebar gets the path only to copy it, and each action has it.
- Keep `CommitAction` for the menu: `Open` has the same meaning in the two types.
- A callback for each action: the panels borrow the app during the drawing.

## Consequences
- A new action is a case of `ProjectAction` and its line in `run`.
- A new place for a drop gives an `Offer`.
- The answers of the dialogs stay requests for the worker: the user confirmed them.
