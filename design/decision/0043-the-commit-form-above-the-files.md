# 0043. The commit form above the files
- Date: 2026-12-23
- Status: accepted

## Context
The form of a commit was under the list "Staged", and it showed only with a staged file. With many files, it was at the
bottom of the window, far from the title. Its field was lower than the one that changes a message, and it looked
different.

## Decision
- The form is above the two lists. It shows also without a staged file: the lists do not move when the user stages the
  first one. The button is off until then, and its tooltip tells why.
- `message_field.rs` has the text field of a message: the form and the change of a message in the details use it.
- "stage all" and "unstage all" are normal buttons on the right of the title of their list.

## Other options
- The form at the top only with a staged file: the first click on "stage" moves the lists under the pointer.

## Consequences
- The two lists share the space below the form.
