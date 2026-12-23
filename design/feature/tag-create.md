# Create a tag
- Date: 2026-12-22
- Status: accepted

## Context
A tag gives a name to a commit, for example for a release. It needed a terminal: see
[0025](../decision/0025-change-the-history-from-the-graph.md).

## Feature
A commit of the graph dropped on the button "new tag" over the graph opens a dialog
([0037](../decision/0037-create-a-tag-with-a-drag.md)):

- one text field for the name, empty;
- "Push it to <remote>" for each remote. No remote is chosen at the start, and one at most is possible.

Enter or "Create" creates the tag. Esc or "Cancel" closes the dialog.

| Case | Result |
|---|---|
| A new name | A lightweight tag at the commit. |
| A name that a tag has | Refused. The tag stays at its commit. |
| A name that is not valid, such as `a b` | Refused. |
| A name that the remote has at a different commit | The tag stays in the repository. The notification gives the reason. |
| A push during a fetch or a push of the project | Refused. The dialog stays open. |
| The push fails | The tag stays in the repository. The notification gives the error of git. |

## Examples
Good: the user creates `v1.2.0` and pushes it to `origin`. The label `v1.2.0` shows on the commit.

Bad: the user writes `v1.2.0`, and the tag exists on a different commit. The app moves it.
