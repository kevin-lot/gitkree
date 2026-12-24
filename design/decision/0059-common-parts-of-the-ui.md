# 0059. Common parts of the UI
- Date: 2026-12-24
- Status: accepted

## Context
Each file made its own buttons, its own dialog and its own rule for Enter. An error there can start an action that the
user did not read.

## Decision
| Part | Use |
|---|---|
| `button.rs` | All the buttons, with one height and one size of text. |
| `button::Link` | A text that does an action. The pointer underlines it. |
| `button::copy` | A text to copy, with its tooltip and its icon. |
| `button::EndButtons` | The end of a dialog or of a form: "Cancel", then the blue button on the right. |
| `Window` (`window.rs`) | All the dialogs: the title, the buttons, Esc and Enter. A dialog is a `Content`. |
| `NameField`, `MessageField` | A line of text, and the message of a commit. |

A dialog chooses its rule for Enter:

| Rule | What Enter does | For |
|---|---|---|
| `Click` | Nothing: the action needs a click. | A force push, a rebase, a deletion on a remote |
| `Read` | Confirms what a frame before showed, not the Enter that opened the dialog. | A local deletion, a reset |
| `Field` | Confirms in the text field. | A name, the options |
| `Message` | Adds a line. Ctrl+Enter confirms. | A squash, a revert |

## Other options
- A red button for a deletion: the text already tells what is lost, and a second color makes the user look for the
  button.
- Change the style of the buttons of egui: the menus and the lists would also change.
- The state of a dialog in the memory of egui: its data is then in two places.

## Consequences
- New code uses these parts, not `egui::Button` or `egui::Window`.
- The small exceptions are the names of the projects, the words of a menu, and the icons in the rows of files.
