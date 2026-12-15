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
- The label on the left has the name of the worktree, as in the sidebar.
- The node is a dashed circle, and a dashed line goes to the last commit of the worktree. They have
  the color of the worktree in the sidebar, also when the user did not select it.
- The main worktree is the first one. The others keep the order of git.
- No line of the history joins the lane of a dashed line: its color goes to the last commit.

### Files
A click on the row shows the worktree and its files on the right, with the icons of
[Commit files](commit-files.md). A click on a file shows its [diff](file-diff.md).

- The comparison is between the last commit and the files on the disk. A staged file and a file that is
  not staged are in the same list.
- A new file is added, also when git does not know it yet. The list does not have the ignored files.
- As in `git status`, only a staged file can be renamed.
- A file in conflict is modified. Its diff shows the text on the disk, with the marks of the conflict.
- The list has a new submodule, but not the changes of a submodule that the last commit has.
- The list does not have the files that a sparse checkout leaves out of the disk.

### Refresh
Nothing watches the files of the worktrees: each folder takes a watch of inotify, and the system has a
limit. The worker reads the worktrees of the active project again:

- each 5 seconds, when the window has the focus;
- at once, when the window gets the focus or when the user opens another project.

The project loads again only when a list of files is different. The open diff is read again each time.
It closes when its file has no change any more.

## Examples
Good: the user changes two files in the worktree `feat/x`, then comes back to the window. The row
"Uncommitted changes (2)" is at the top, in the color of `feat/x`.

Bad: each clean worktree has a row "Uncommitted changes (0)".
