# Uncommitted changes
- Date: 2026-12-14
- Status: accepted

## Context
The graph showed only the commits. The user had to run `git status` in each worktree to find the work
that is not committed.

## Feature
The first rows of the graph show "Uncommitted changes (n)": one row for each worktree with changes,
where `n` is the number of files. A clean worktree has no row.

### Row
- The row has no label: the dashed line goes to the branch. The details show the name of the worktree.
- The node is a dashed circle, and a dashed line goes to the last commit of the worktree. They have
  the color of the last commit of the worktree, as in the sidebar.
- The main worktree is the first one. The others keep the order of git.
- No line of the history joins the lane of a dashed line: its color goes to the last commit.

### Files
A click on the row shows the worktree and its files on the right, in two lists, with
the icons of [Commit files](commit-files.md). A click on a file shows its [diff](file-diff.md).

| List | Comparison | Diff of a file |
|---|---|---|
| Not staged (n) | The files on the disk and the index. | The index to the disk. |
| Staged (n) | The index and the last commit. | The last commit to the index. |

- The lists have the order of the work: the user stages the files, then commits them. The
  [commit form](commit.md) is under "Staged".
- A list without a file is not shown. When the two lists have files, the first one takes half of the
  height at most.
- A file that is staged, then changed again, is in the two lists, with a different diff in each one.
  The `n` of the row counts it one time.
- A new file that git does not know yet is added, in "Not staged". The lists do not have the ignored
  files.
- As in `git status`, only a staged file can be renamed.
- A file in conflict is modified, in "Not staged" only. Its diff shows the text on the disk, with the
  marks of the conflict.
- The lists have a new submodule, but not the changes of a submodule that the last commit has.
- The lists do not have the files that a sparse checkout leaves out of the disk.
- A button stages or unstages a file, or all the files of a list: see [File staging](file-staging.md).

### Refresh
Nothing watches the files of the worktrees: each folder takes a watch of inotify, and the system has a
limit. The worker reads the worktrees of the active project again:

- each 5 seconds, when the window has the focus;
- at once, when the window gets the focus or when the user opens another project.

The project loads again only when one of the two lists of files is different. The open diff is read again each time.
It closes when its file has no change any more.

## Examples
Good: the user changes two files in the worktree `feat/x`, then comes back to the window. The row
"Uncommitted changes (2)" is at the top, in the color of `feat/x`.

Bad: each clean worktree has a row "Uncommitted changes (0)".
