# Diff of a file
- Date: 2026-12-24
- Status: accepted

## Context
The list of the files does not tell what changes in them.

## Feature
A click on a file shows its diff in the center, in place of the graph. The list stays on the right. The cross, `Esc`
or a second click hides the diff: the file stays selected, and the graph comes back at the same place.

- The diff has 3 lines of context, and the old and the new line numbers. A copy takes only the text of the lines.
- In a line that replaces another one, the characters that change have a stronger color: see
  [the changed characters](#changed-characters).
- When a commit changes the line endings, a changed line that ends with CRLF shows `^M`.
- When there is no text to show, a message tells why: a binary file, an empty file, a new type, a file that is too
  large…
- The code has the [colors of GitHub](#colors-of-the-code).
- The scroll bar has a soft [mark](#marks-of-the-scroll-bar) at the place of each change.

### Buttons
The app keeps each choice for the other files, and after a restart.

| Button | Effect |
|---|---|
| Unified or Split | One text, or the old one on the left and the new one on the right. In Split, a selection stays in its side. |
| Long lines (↵) | A line that is too long [continues below](#long-lines), in place of the horizontal scroll. |
| Whitespace (¶) | Hides the changes that are only whitespace, and the blank lines. |
| Moved lines | Shows in gray the lines that only change their place. |
| All the file | Shows all the lines of the file. |

The person shows the [commit of each line](#commit-of-each-line): the app also keeps this choice. The clock opens the
[history of the file](#history-of-the-file), which does not stay open after a restart.

In a narrow window, the buttons go under the name of the file. The one of the IDE stays on the right of the name.

### Open in the IDE
The arrow that leaves a square opens the file in IntelliJ IDEA, at the first change on the screen. The tooltip gives the
line. Without a change on the screen, it is the first line on the screen.

- The button is there for a change that is not committed. The file is the one of the worktree of the diff.
- A deleted file has no button. A file of a commit has none too: the one on the disk can be different.
- The line has the number of the diff. For a staged change, the file on the disk can have other lines.
- The app reads the program in the menu entry `jetbrains-idea.desktop` when it starts. Without this entry, there is no
  button. Thus macOS has none.
- When the file or the IDE is missing, a notification tells it.

### Colors of the code
- The keywords, the texts, the comments, the numbers, the functions and the types have the colors of GitHub. Each theme
  has its own colors: Light, Dark, and the two ones with more contrast.
- The name of the file gives the language, or its first line, such as `#!/bin/bash`. An unknown language has no color.
- The diff shows at once, and the colors come after: 1 s for a file of 6000 lines, much less for a usual one.
- The red and green backgrounds stay. A moved line that is gray has no color.
- The engine is not the one of GitHub: a word can have a different color.

`syntax.rs` finds the words with syntect: see the
[decision 0066](../decision/0066-syntect-for-the-colors-of-the-code.md).

### Long lines
By default, a long line goes out of the screen, and the horizontal scroll shows its end. With the button, it continues
on the next line.

- The cut is after a space, or else after a dash or another punctuation mark, or else inside the word.
- The numbers, the sign and the commit of the line are only on its first line on the screen.
- In Split, the two sides of a row have the same height.
- A copy gives the line in one piece, without the cuts.
- When the button or the width of the window changes the heights, the same line stays at the top of the screen.

`diff_rows.rs` counts the lines on the screen of each row with the rule of egui, but without its layout. Thus a diff of
50,000 lines takes 50 ms.

### Marks of the scroll bar
The marks tell where the changes are in a long diff, above all with "All the file".

- The deleted lines are on the left of the bar in red, and the added ones on the right in green. A moved line is gray
  when the diff shows it in gray.
- A click on a mark goes to its change.
- A short change has a mark of 3 px at least. Changes that are very near are one mark.
- The marks are on the two sides of the bar: the handle stays visible between them.
- A new or a deleted file has no mark: all its lines change. A diff that fits on the screen has no bar.

### History of the file
The clock shows the commits that change the file, above its diff: title, author and age, the last one first.

- It starts at the commit of the diff. For a change that is not committed, it starts at the last commit of the worktree.
- A click on a commit, or ↑ / ↓, selects it and shows its diff of the file. The list stays the same.
- The list follows a file that has a new name. It does not follow a copy, which `git log --follow` does.
- A merge is in the list only when its file is different from the file of each parent.
- The list has only the commits that the app loaded.
- Another file has its own history: the list starts again. The history closes with the diff.
- The list is read-only: it does not put an old version back.

### Commit of each line
The person opens a column on the left of the diff, as `git blame`: the title and the age of the commit that wrote each
line.

- A group of lines with the same commit has one title, on its first line. The first line on the screen also has it.
- A click on a title selects the commit and shows its diff of the file, with the name that the file had. A tooltip gives
  the full title, the author and the age.
- A deleted line has no commit. A line that is not committed has "Uncommitted".
- A commit that the app did not load has its short id, and no click.
- The search follows a file that has a new name, and it has no limit of commits.
- One search runs at a time: libgit2 cannot stop it. The last file waits, the files between are skipped.

### Changed characters
- A deleted line is compared with the added line of its row in Split. Unified shows the same characters.
- A word that changes has one marked part: `login` and `logout` mark `in` and `out`.
- Two lines with less than half of their text in common have no mark: all the line is new.
- A moved line has no mark. A change of the spaces has one only when the diff shows the whitespace.

### Moved lines
- A block is moved when the diff deletes it in one place and adds it in another place of the same file.
- The indentation can change, by the same characters for all the lines of the block. A line with a different change
  stays red and green.
- A block has 20 letters or digits at least, as in git: a `}` alone is not moved.
- A deleted block goes to one place: a second copy of it stays green.

libgit2 does not have `git diff --color-moved`: `moved_lines.rs` finds these lines.

## Examples
Good: the user reads the diff of `app.rs`, then clicks `worker.rs`: the center shows the diff of `worker.rs`.

Good: the user finds an error in the change of `cart.rs`, and corrects it in the IDE at the same line.

Good: the user reads a long sentence of `README.md` in Split, and wraps the lines: there is no horizontal scroll.

Good: the user opens the history of `cart.rs`, and presses ↓ to see how each commit changes it.

Good: the user reads a strange line, and clicks its title in the column: the commit explains it.

Bad: the diff hides the list of the files. The user must close it before each file.
