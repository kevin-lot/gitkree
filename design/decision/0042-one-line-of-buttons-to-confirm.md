# 0042. One line of buttons to confirm
- Date: 2026-12-23
- Status: accepted

## Context
Each dialog put its own buttons at its end. "Save" and "Create" were blue, but "Delete", "Remove", "Reset", "Force push"
and "Commit" were gray, as "Cancel". "Delete on origin" had a red text, and "Commit" was on the left. The user did not
find the button that confirms at one place, with one color.

## Decision
- `button::EndButtons` draws the end of each dialog and of each form: the button that confirms is blue and on the right,
  and "Cancel" is gray and before it.
- The caller gives only the text of the button, and tells if it is ready. It gets the choice of the user:
  `EndChoice::Main` or `EndChoice::Cancel`.
- A form can add a tooltip, a spinner during the work, and its own content on the left of the line. The commit form has
  no "Cancel".
- The rule for Enter stays in each dialog: Enter does not start a force push, a rebase or a delete on a remote.

This replaces the kind `main` of the buttons of [0038](0038-one-place-for-the-buttons.md): only `EndButtons` makes a
blue button.

## Other options
- A red button for an action that deletes: the title and the text of the dialog already tell what is lost, and a second
  color for the same place makes the user look for the button.

## Consequences
- A new dialog uses `EndButtons`: it does not choose a color or a side.
