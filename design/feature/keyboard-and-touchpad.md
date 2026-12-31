# Keyboard and touchpad
- Date: 2026-12-24
- Status: accepted

## Context
A review file by file needed a click for each file. On Wayland, winit and egui stop the content at once when the fingers
leave the touchpad.

## Feature

### Keyboard
| Key | Action |
|---|---|
| ↑ / ↓ | The row before or after in the graph. Without a selection, the first row. In the [history of a file](file-diff.md#history-of-the-file), the commit before or after. |
| ← / → | The file before or after. A shown diff follows, and a hidden diff stays hidden. |
| Enter | Shows the diff of the selected file, or hides it. Without a selected file, selects the first one. |
| Esc | Hides the diff. The file stays selected. Without a diff, closes the search of the graph, then the one of the projects. |
| Ctrl+F (Cmd on macOS) | Opens the [search](graph.md#search) in place of the diff. In an open search, selects its text. |
| Ctrl+P (Cmd on macOS) | Goes to the field that [searches a project](sidebar.md#search-a-project). |
| Ctrl+Q, Ctrl+Plus, Ctrl+Minus, Ctrl+0 (Cmd on macOS) | The commands of [the menus](window.md#menus). |
| Enter or ↓, Shift+Enter or ↑ | In the field of the search: the commit after or before that has the text. |

- The selection does not go round: ↓ on the last row does nothing.
- The files that are not staged and the staged ones make one list.
- A new row of the graph has no selected file: a shown diff closes.
- A text field with the focus, an open menu or an open dialog keeps the keys. Another key with Shift or
  Ctrl does nothing.
- The worker reads a diff only when it is shown.

### Touchpad
`touchpad.rs` corrects the events before egui reads them, for all the lists.

- The content follows the fingers without a delay.
- When the fingers leave the touchpad, the content continues with their last speed, then slows down. It does not
  continue when the fingers rest before they leave.
- A click, a key, a new scroll or a move of the pointer stops the content.
- The zoom and the wheel of a mouse do not change.

## Examples
Good: the user presses ↓ to select a commit, → to select its first file, Enter to show its diff, then → to read the diff
of each next file.

Bad: the user opens a file while the content continues, and its diff scrolls.
