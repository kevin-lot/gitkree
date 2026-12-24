# Commit details
- Date: 2026-12-15
- Status: accepted

## Context
The row of a commit had its author and its date, which left little space for the message. The details
showed only the author, with the date of the committer, and the co-authors stayed in the message.

## Feature
### Row of the graph
The row shows the tags, the summary, then the start of the description in gray, on one line. A text
that is too long ends with "…". The row has no author and no date: the details have them, and the
[time marks](time-marks.md) give the age.

### Panel on the right
From the top to the bottom:

1. The short id on the left: a click copies the full id. On the same line, the ids of the parents
   on the right, in the color of the text, each with an arrow that goes up on its right: a click on
   a parent goes to it. The pointer underlines an id. A parent that is not loaded is gray.
   A line separates them from the summary.
2. The summary.
3. The description, with a line on its left. It takes the height of its text, up to 12 lines. The line below a
   long one changes this limit, to 8 lines at least, and the app keeps it.
   A low window makes it lower than that, to keep space for two files, and the height comes back when the window is
   larger again. A commit without a description does not have this part.
4. The people of the commit and the worktrees, in one block.
5. The [files](commit-files.md).

The same space is above and below each separator ([0031](../decision/0031-one-scale-for-the-spaces.md)). The width of the
panel stays after a restart and after an update of the app.

### Change the message
A click on the title, or on the pencil after its last word, puts the message in a text field. The pointer underlines the
title ([0049](../decision/0049-one-element-for-a-text-to-click.md)). "Save" or Ctrl+Enter writes the
commit again, and "Cancel" forgets the text.

- The pencil shows when a checked out branch has the commit, and when no merge is after it.
- The branch that gets the message is on the left of the buttons: "on feat/cart", with its dot. The other branches keep
  the old commit.
- When more than one checked out branch has the commit, an arrow is after the name. A click opens the list of the
  branches. After the choice, the field has the focus again.
- A warning shows when a remote has the commit or one after it.
- After the write, the new commit is selected, and the notification has the button "undo".
- The refusals are the ones of the [other actions](commit-actions.md#refusals). The text stays for the next try.

### People
| Line | Content |
|---|---|
| Author | The name, then the time and the day when the author wrote the change. |
| Committer | The name, then the time and the day of the commit. Always visible, also when it is the author. |
| Co-author | The first co-author, then `+n` for the others. The line is absent when there is none. |

- The emails are on the names, and the names of the other co-authors are on the `+n`, with the mouse.
- Git has no field for the co-authors. They come from the trailers at the end of the message:
  `Co-authored-by: Name <email>`, with small or capital letters.
- The description does not show these trailers again, with their continuation lines. It keeps the other ones, such as `Reviewed-by`.

## Examples
Good: a message ends with three `Co-authored-by` lines. The panel shows the first name and `+2`.

Bad: a message quotes `Co-authored-by: Ann` in the middle of its text, and Ann becomes a co-author.
