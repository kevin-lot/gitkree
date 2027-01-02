# Parts of the UI
- Status: applied

New code uses the common parts, not `egui::Button` or `egui::Window`. With its own button or its own rule for
Enter, a dialog can start an action that the user did not read.

| Part | Use |
|---|---|
| `button.rs` | The buttons, with one height and one size of text. |
| `button::Link` | A text that does an action. The pointer underlines it. |
| `button::copy` | A text to copy, with its tooltip and its icon. |
| `button::EndButtons` | The end of a dialog or of a form: "Cancel", then the button that confirms. |
| `Window` (`window.rs`) | All the dialogs: the title, the buttons, Esc and Enter. A dialog is a `Content`. |
| `NameField`, `MessageField` | A line of text, and the message of a commit. |
| `Loaded` (`loaded.rs`) | The data of the worker: it loads, it has an error, or it is ready. |
| `Planned` (`planned.rs`) | What a dialog waits for before the user can confirm. |
| `Report` (`report.rs`) | What an action did, with its undo. |

- The exceptions are the names of the projects, the words of a menu or of a list, and the icons in the rows of
  files.
- The button that confirms is blue. It is red only for a discard, which has no undo. Not red for the other
  deletions: the text already tells what is lost, and a second color makes the user look for the button.
- Not a change of the style of the buttons of egui: the menus and the lists would also change.
- The data of a dialog is in the dialog, not in the memory of egui: it would be in two places.
- A concept gets a type only when it has data **and** a behaviour. Two lines that look the same are not a
  concept.

## Enter in a dialog

| Rule | What Enter does | For |
|---|---|---|
| `Click` | Nothing: the action needs a click. | A force push, a rebase, a discard, a deletion on a remote |
| `Read` | Confirms what a frame before showed. | A local deletion, a reset, an abort |
| `Field` | Confirms in the text field. | A name, the options |
| `Message` | Adds a line. Ctrl+Enter confirms. | A squash, a revert |

With `Read`, the Enter that opened the dialog does not confirm it.

## The tests of the UI

The tests use `egui_kittest`, from the authors of egui: a type of our own would change with each version of
egui. It is a dev-dependency, so it is not in the app. It has the version of egui: change them together.

- `screen.rs` adds what the library does not have: the theme of the app, a window without a margin, the
  answers of the frames, and the texts that the app paints itself, which the accessibility tree does not have.
- `touchpad.rs` and `system_theme.rs` keep their own input: they test the raw events, not a window.
- A field needs a name for the accessibility tree: `labelled_by` the label next to it, or `accessible_name`.
- Two widgets with the same id stop a test.
