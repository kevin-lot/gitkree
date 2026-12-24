# 0050. One field for the message of a commit
- Date: 2026-12-24
- Status: accepted

## Context
The commit form and the change of a message had the same text field. The dialog of a squash or of a revert had its own
one, with a different look and a different height, and only a click confirmed it. Two of the three had their own code for
the focus.

## Decision
- `MessageField` is the field of the three: the frame, the 6 rows, the height of a long message, the focus and Ctrl+Enter.
- Ctrl+Enter confirms the dialog of a squash or of a revert. Enter adds a line.
- This adds the rule `Message` to the ones for Enter in [0045](0045-one-window-for-the-dialogs.md).
- The buttons are not in the field: `EndButtons` ([0042](0042-one-line-of-buttons-to-confirm.md)) has them.

## Other options
- Only a click in the dialog: the same field would have two rules.

## Consequences
- A new message of several lines uses `MessageField`. In a dialog, it gives the rule `Message`.
