# Usage

Start the app, add a repository, and read the window.

## Start the app

```bash
gitkree                      # opens the app with the saved projects
gitkree ~/dev/my-repo        # adds a repository when the app starts
gitkree --dump ~/dev/my-repo # no UI: writes the worktrees, the branches and 50 commits of the graph
gitkree --version            # no UI: writes the version
```

To start it from the sources without an install, use `cargo run --` in place of `gitkree`.

To add a repository, click "Add repository…", or drag a folder into the window. If the
folder is a linked worktree, gitkree finds its main repository.

The app saves the projects and the selection every 30 seconds, and when it stops.

## The window

### Sidebar
The sidebar shows each project and a list of its branches and worktrees, sorted by name. An
icon tells what each item is:

| Icon | Item |
|---|---|
| branch (Phosphor `git-branch`) | A local branch. |
| cloud (Phosphor `cloud`) | A remote branch, such as `origin/main`. |
| folder (Phosphor `folder`) | A worktree: a local branch that a worktree has, or a worktree without a branch ("detached"). |

Click an item to select it and see its commits in the graph, and click it again to clear it. A
selected item has a background and a bar in the color of its commits in the graph, and its icon
has that color. Hover a worktree to see its folder. Right-click a project or a worktree, then
"Open folder", to open its folder in the file manager.

### Switch
Double-click a branch, in the sidebar or on its label in the graph, to switch the main worktree to
it. A remote branch such as `origin/feat-x` gives the local branch `feat-x`, and gitkree creates it
when it does not exist. A notification gives the result.

gitkree refuses the switch, and changes nothing, when:

- another worktree has the branch: gitkree then selects this worktree;
- the switch would lose a change that is not committed: the message names the files;
- a merge, a rebase or another operation of git is not finished;
- the repository has a sparse checkout, or uses a filter of files such as Git LFS in its
  `.gitattributes`: use git.

### Graph
The graph shows the history in topological order. A merge is a hollow circle.

The main branch is always in the first lane on the left: the default branch of `origin`, else
`main`, else `master`. Its first parents stay in this lane, and the other branches join it.

On the left of the lanes, a label shows the branches of each commit: blue for a local branch,
gray for a remote branch (`origin/…`). Each label starts with the icon of its kind, as in the
sidebar, and a tag label with a tag icon. The branch labels are aligned on the left and have the same
width (180 px): a long name ends with "…". When a commit has more than one branch, the row shows the first branch (a local one if
possible), and on its right a label `+N` with the number of the other branches. Put the mouse on
the row to see all the branches in a column.

On the right of the lanes, discreet gray-beige labels show the tags, before the message, in the same way:
the first tag and a label `+N`. The tag labels are narrower (100 px). Put the mouse on the row to see all the tags in a column.

The lanes and the commits have the color of the selected item that contains them, the same color as in
the sidebar. When more than one selected item contains a commit, the branch of the main worktree
gives the color, then the first item of the sidebar. So a branch has its color only on the commits
that these items do not have. The commits that no selected item contains are gray.

A ring around a commit marks the last commit of a selected item.

A thin line with a text on its right, such as "1 day ago", shows the age of the commits below it. See
[the ages](../design/feature/time-marks.md#ages).

At the top, a row "Uncommitted changes (n)" shows each worktree with changes that are not committed.
Its dashed line goes to the last commit of the worktree.

The message of a commit is followed by the start of its description, in gray.

### Details
Select a commit to see its short id, its full message, its author, its committer, its co-authors and
its parents. Click the id to copy the full id, and hover it to see the full id. Drag the line below
the description to change its height. Hover a name to see its email, and `+n` to see the other
co-authors. Click a parent to go to it. "Worktrees" lists the
worktrees whose HEAD contains the commit. Hover a worktree to see its folder.

"Files" lists the files that the commit changes, compared to its first parent: a plus is
added, a minus is deleted, a pencil is modified, and an arrow is renamed (`old → new`).

Click a file to see its diff in place of the graph, and click another file to see the next one. The
cross, `Esc` or a second click on the file closes the diff. "Split" puts the old text on the left and
the new one on the right.

Click "Uncommitted changes" to see the files of the worktree that are not committed, staged or not,
and click a file to see its diff.

### Notifications
A card at the bottom right gives the result of an action, such as a switch. It shows the name of the
project, and an error in red. A bar shows the time that is left: 5 s, or 10 s for an error. Put the
mouse on the card to stop the time. The next notification comes at the same place, at its turn.

### Refresh
The app refreshes when the refs, HEAD, the index or the list of the worktrees change. It reads the
files of the worktrees every 5 seconds, when the window has the focus. When a
project shows an error, correct the cause, then click "Retry" below the error.
