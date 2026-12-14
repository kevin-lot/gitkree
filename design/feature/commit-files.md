# Commit files
- Date: 2026-12-13
- Status: accepted

## Context
The details of a commit gave its message and its author, but not the files that it changes.

## Feature
The panel on the right shows "Files (n)" below the [details](commit-details.md) of the selected
commit, with one line for each changed file. The line starts with an icon. Hover it to see its name.

| Icon | Change |
|---|---|
| Green plus | The commit adds the file. |
| Red minus | The commit deletes the file. |
| Yellow pencil | The commit changes the file. |
| Blue arrow | The commit renames the file: the line shows `old → new`. |

- The list compares the commit to its first parent. For a merge, it gives what the merge brings to
  the branch. The first commit of a history adds all its files.
- When the commit adds and deletes too many files, only the files with the same content are shown as
  renamed: see [Limits](../limits.md).
- The worker reads the list when the user selects the commit. A spinner shows until then.
- When the repository cannot give the list (a parent that a shallow clone does not have), the panel
  shows the error.
- A click on a file shows its [diff](file-diff.md).

## Examples
Good: a commit moves `doc/a.md` to `doc/b.md` and changes one line. The list has one line: a
blue arrow and `doc/a.md → doc/b.md`.

Bad: the same commit gives two lines, a deleted `doc/a.md` and an added `doc/b.md`.
