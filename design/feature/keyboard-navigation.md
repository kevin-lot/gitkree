# Keyboard navigation
- Date: 2026-12-19
- Status: accepted

## Context
The user had to click each commit and each file to read a history. A review of a commit file by file
asked for a click on the list, then on the diff, for each file.

## Feature
The arrows move the selection, and Enter shows the diff. The selected file and its diff are one
thing: the diff is the view of the selected file, shown or hidden.

| Key | Action |
|---|---|
| ↑ / ↓ | The row before or after in the graph: uncommitted changes or a commit. The details follow. |
| ← / → | The file before or after in the details. A shown diff shows the new file. A hidden diff stays hidden. |
| Enter | Shows the diff of the selected file, or hides it. Without a selected file, selects the first file and shows its diff. |
| Esc | Hides the diff. The file stays selected. |

### Rows
- Without a selection, ↑ or ↓ selects the first row.
- The rows do not go round: ↑ on the first row and ↓ on the last row do nothing.
- The graph scrolls the least to show the selected row.
- A new row has no selected file: a shown diff closes, and the graph comes back.

### Files
- Without a selected file, → selects the first file. ← does nothing.
- The files do not go round.
- In the uncommitted changes, the staged files then the files that are not staged make one list: →
  on the last staged file selects the first file that is not staged.
- The file list scrolls the least to show the selected file.
- The files of a commit come from the worker: before they come, ← and → do nothing.

### Clicks
- A click on a file selects it and shows its diff.
- A click on the selected file shows its diff or hides it.

### Keys that the app does not take
- A text field with the focus, an open menu or an open dialog keeps the keys.
- A key with a modifier (Shift, Ctrl) does nothing.

### Diff of a hidden file
The worker reads the diff of a file only when it is shown: a quick run through the files with → does
not ask for the diff of each file.

## Examples
Good: the user presses ↓ to select a commit, → to select its first file, Enter to show its diff,
then → to read the diff of each next file.

Bad: the user presses Esc to read the graph again, and the selection of the file is lost: Enter must
show the same file again.
