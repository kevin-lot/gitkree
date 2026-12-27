# Details of a commit
- Date: 2026-12-24
- Status: accepted

## Context
A row of the graph has only the message. The other data of a commit need a place.

## Feature
The panel on the right shows the selected commit, from the top to the bottom:

1. The short id: a click copies the full one. On its right, the ids of the parents: a click goes to the parent.
2. The title.
3. The description, up to 12 lines. A drag of the line below a long one changes this limit.
4. The people, and the worktrees that have the commit.
5. The files.

### People
- The author and the committer always show, each with a date.
- The co-authors come from the trailers `Co-authored-by` at the end of the message. The first one shows, then `+n`. The
  description does not repeat these trailers.
- The emails are in the tooltips.

### Change the message
A click on the title puts the message in a text field. "Save" or Ctrl+Enter writes the commit again.

- It is possible when a checked out branch has the commit, and when no merge is after it.
- The branch that gets the message is on the left of the buttons. When more than one checked out branch has the
  commit, a click on the name opens their list. The other branches keep the old commit.
- A warning shows when a remote has the commit or one after it.
- The [refusals and the undo](commit-actions.md#refusals) are the ones of the other actions. The text stays after a
  refusal.

### Files
An icon tells the change: a green plus, a red minus, a yellow pencil, or a blue arrow for a rename, `old → new`. A click
shows the [diff](file-diff.md). The comparison is with the first parent: a merge shows what it brings to the branch.

### Lines
Each list of files has the number of the added lines in green, and of the deleted lines in red: `+6 −3`. The total is
next to the title of the list, and each file has its own numbers at the end of its row.

- It is the same in the files of a commit, of [several commits](commit-actions.md#several-commits), of a stash, and of
  the [changes that are not committed](commit.md#lists).
- For several commits, a line that one commit adds and the next one changes counts one time: it is one diff.
- A zero does not show. A file that is not a text has the word "binary".
- A conflict, a file that becomes a link, a different repository, a file of more than 2 MB and a file that cannot be
  read have no number.
- The list shows at once, and the numbers come after.
- A long path goes under the numbers. A scroll to the right shows all of it.

## Examples
Good: a message ends with three `Co-authored-by` lines. The panel shows the first name and `+2`.

Bad: a message quotes `Co-authored-by: Ann` in the middle of its text, and Ann becomes a co-author.
