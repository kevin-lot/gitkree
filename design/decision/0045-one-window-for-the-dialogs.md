# 0045. One window for the dialogs
- Date: 2026-12-24
- Status: accepted

## Context
Eleven files had the same code to open a window and to close it with Esc. Each one had its own answer, and `dialog.rs`
had one more function for each of them. The rule for Enter was written again in most of the files: an error there can
start an action that the user did not read.

## Decision
- `window.rs` has the `Window`: the title, the buttons, Esc and Enter. A dialog is a `Content`: it gives its texts, it
  draws its middle, and it gives the answer of its main button. Without an answer, the button is off.
- The app reads one type, `Answer`: ask the worker, close, refuse a text, run a request, or save the options.
- The dialog chooses the rule for Enter:

| Rule | What Enter does | Dialogs |
|---|---|---|
| `Click` | Nothing: the action needs a click. | Force push, rebase, delete on a remote, change of the history |
| `Read` | Confirms what a frame before showed, not the Enter that opened the dialog. | Delete a branch, remove a worktree, soft reset |
| `Field` | Confirms in the text field. Without an answer, the field keeps the focus. | Setting, tag, worktree, options |

- `planned.rs` has `Planned`: what a dialog waits for. It waits, it is refused, or it is ready.
- `name_field.rs` has `NameField`: a line of text that takes the focus when the dialog opens.

This replaces the last point of the decision of [0042](0042-one-line-of-buttons-to-confirm.md): the rule for Enter is
not in each dialog any more.

## Other options
- A function that draws the window, with the state of Enter in each dialog: a new dialog can forget this state.
- The state in the memory of egui: the data of a dialog is then in two places.

## Consequences
- A new dialog implements `Content`, and it must choose a rule for Enter.
- The tests of `dialog.rs` check Enter, Esc and "Cancel" for each dialog.
- The field of several lines of the change of the history is not a `NameField`: it is a part of the message of a commit.
