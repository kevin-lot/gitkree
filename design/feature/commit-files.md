# Commit files
- Date: 2026-12-13
- Status: accepted

## Context
The details of a commit gave its message and its author, but not the files that it changes.

## Feature
The panel on the right shows "Files (n)" below the message of the selected commit, with one line for
each changed file.

| Letter | Change |
|---|---|
| `A` | The commit adds the file. |
| `D` | The commit deletes the file. |
| `M` | The commit changes the file. |
| `R` | The commit renames the file: the line shows `old → new`. |

- The list compares the commit to its first parent. For a merge, it gives what the merge brings to
  the branch. The first commit of a history adds all its files.
- When the commit adds and deletes too many files, only the files with the same content are shown as
  renamed: see [Limits](../limits.md).
- The worker reads the list when the user selects the commit. A spinner shows until then.
- When the repository cannot give the list (a parent that a shallow clone does not have), the panel
  shows the error.
- There is no diff, and a click on a file does nothing.

## Examples
Good: a commit moves `doc/a.md` to `doc/b.md` and changes one line. The list has one line:
`R doc/a.md → doc/b.md`.

Bad: the same commit gives two lines, `D doc/a.md` and `A doc/b.md`.
