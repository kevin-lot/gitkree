# File diff
- Date: 2026-12-14
- Status: accepted

## Context
The details of a commit gave the list of its files, but not what changes in them.

## Feature
A click on a file of "Files (n)" shows its diff in the center, in place of the graph. The list stays
on the right: a click on another file shows its diff. The row of the selected file has a background.

- The cross on the right, `Esc` or a second click on the file hides the diff: the file stays
  selected, and a click or Enter shows its diff again. With an open menu, `Esc` closes only the menu.
  The graph comes back with the same scroll position and the same commit.
- The selection of the file ends when the user selects another commit, or when a refresh removes the
  commit from the history.
- The keyboard selects the files and shows the diff: see [keyboard navigation](keyboard-navigation.md).
- The diff has 3 lines of context, and the old and the new line numbers. The added lines are
  green, and the deleted lines are red. A copy takes only the text of the lines.
- When a commit changes the line endings, the changed lines that end with CRLF end with `^M`, as in
  git. A copy does not take this mark.
- The comparison is the same as in [Commit files](commit-files.md): the first parent, and the old
  path for a renamed file.
- With [several commits](commit-actions.md#changes-of-several-commits), the diff shows their changes together. Their
  number is before the path.
- The worker reads the diff when the user selects the file. A spinner shows until then.

A message takes the place of the text in these cases:

| Case | Message |
|---|---|
| A binary file | There is no text to show. |
| An added or a deleted file without content | The file is empty. |
| A modified file with the same text | The file has the same text. Its mode or its staged version is different. |
| A file that becomes a link, or a link that becomes a file | The file has a new type. |
| A folder that is a different repository | The folder is a different git repository. |
| A renamed file with the same text | The file has a new name, and the same text. |
| A file that is too large: see [Limits](../limits.md) | The file is too large. |
| Only the whitespace changes, and the whitespace is hidden | Only the whitespace changes. |
| An error of the repository | The error. |

### Modes
All the buttons of the diff are on one line, with the same height. A thin line separates two groups, and only a button
that is on has a background.

Two icon buttons, at the top on the right, change the mode: rows for "Unified" and columns for
"Split". The button of the mode has the background of a selection. The app keeps the mode for the other files and after a restart.

- Unified, the default: the deleted lines are above the added ones.
- Split: the old text is on the left, and the new one on the right. The added lines are on the right of
  the deleted lines that they replace. A side without a line has a discreet background.
- In the split mode, the two sides scroll together, and a selection of the text stays in its side.

There are no syntax colors.

### Whitespace
A pilcrow button (¶), on the right of the modes, hides the whitespace or shows it again. It is a
toggle, not a mode: it has the background of a selection when it hides the whitespace. The app keeps
it for the other files and after a restart.

When it hides the whitespace:

- A line whose change is only whitespace (indentation, spaces at the end) is not a change.
- An added or a deleted line that is blank is not in the diff, also near another change.
- A group of lines with no change left is not in the diff.
- A file whose change is only whitespace shows "Only the whitespace changes".

The worker reads the diff again with the libgit2 options `ignore_whitespace` and
`ignore_blank_lines`, then removes the blank lines that libgit2 keeps near another change.

### Moved lines
A button with two squares and arrows, on the right of the pilcrow, shows in gray the lines that only change their place.
It is a toggle, as the pilcrow, and the app keeps it for the other files and after a restart. It is off at the start.

- A block is moved when the diff deletes it in one place and adds it in another place. The two places are gray, and they
  keep their `-` and `+`.
- The indentation can change, by the same characters for all the lines of the block. A line of the block with a
  different change, such as a line that goes out of a loop, stays red and green. The rest of the text and the line
  ending cannot change.
- A block has 20 letters or digits at least, as in git: a `}` alone is not moved.
- A deleted block goes to one place: a second copy of it is a new text, and stays green.
- A line that changes in a moved block stays red and green.
- Only the file of the diff counts: a block that goes to a different file stays red and green.

The worker finds the moved lines with each diff (`moved_lines.rs`): libgit2 does not have `git diff --color-moved`. The
button only changes the colors.

### All the file
A button with two arrows that go up and down, on the right of the moved lines, shows all the lines of the
file or only the lines near the changes. It is a toggle, as the pilcrow, and the app keeps it for the
other files and after a restart.

- When it is on, the diff is one group of lines: the full file, with the added and the deleted lines
  in their colors.
- It works in the two modes and with the pilcrow.
- The limit of the lines stays: a longer file is cut, with the warning.

The worker reads the diff again with the largest number of lines of context that libgit2 accepts.

## Examples
Good: the user selects a commit, clicks `app.rs`, reads its diff, then clicks `worker.rs`: the center
shows the diff of `worker.rs`.

Bad: the diff hides the list of the files. The user must close it before each file.
