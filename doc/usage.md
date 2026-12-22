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

The app saves the projects every 30 seconds, and when it stops.

## The window

### Sidebar
The sidebar is an accordion: click the title of a project to open it, and the others close. The active
project is always open. A project has three parts:

1. **Worktrees.** Each worktree is a card: the name of its folder, "clean" or the number of files
   that are not committed, then its branch. The main worktree is first, with a colored border. A
   worktree without a branch shows "detached at <id>" in orange.
2. **Branches.** The local branches. A branch that is checked out in a worktree shows a tree and "in <worktree>":
   a branch can be in one worktree only, and a worktree has one branch at a time.
3. **Remote.** The remote branches, such as `origin/main`.

An item has the color of its branch in the graph. Click an item to see its last commit: the graph
scrolls to it, and the details show it. Hover the name of a worktree to see its folder.

The branch of a linked worktree shows its distance to the main worktree: `↑1 ↓2 main` is one commit
that the main worktree does not have, and two commits of the main worktree that it does not have.
A local branch with an upstream shows on its right the commits to push (`↑2`) and to pull (`↓5`).
These counts use the remote branches of the last [fetch](#fetch).

The icons, in the sidebar and in the graph:

- A tree is a worktree, or a branch that is checked out in a worktree.
- A cloud is a remote branch.
- A local branch that is not checked out has no icon.

The sidebar becomes wider by itself to show the names of the active project, up to 520 px. Drag its
border to make it wider.

### Switch
Double-click a branch, in the sidebar or on its label in the graph, to switch the main worktree to
it. A remote branch such as `origin/feat-x` gives the local branch `feat-x`, and gitkree creates it
when it does not exist. A notification gives the result.

Drag a free branch of the sidebar (a local branch without a tree, or a remote branch) onto a
worktree card to switch this worktree to it. During the drag, a zone "Drop here: new worktree"
shows under the cards: a drop there creates a worktree for the branch, as `git worktree add`. "New
worktree" in the menu of a free local branch does the same. The folder of the new worktree is next
to the project: `<parent>/.worktrees/<project>-<branch>`, with `-` in place of each `/`. It is
refused when the folder exists.

gitkree refuses the switch, and changes nothing, when:

- another worktree has the branch: gitkree then selects this worktree;
- the switch would lose a change that is not committed: the message names the files;
- a merge, a rebase or another operation of git is not finished;
- the repository has a sparse checkout, or uses a filter of files such as Git LFS in its
  `.gitattributes`: use git.

### Remove a worktree
Right-click the folder name of a linked worktree card, then "Remove worktree…", and confirm. gitkree
deletes the folder of the worktree, as `git worktree remove`. Its branch stays, free on the shelf.
The main worktree cannot be removed.

The removal is refused, and changes nothing, when the worktree has changes that are not committed
(new files too), when it is locked (`git worktree lock`), or when it has an initialized submodule.

A worktree whose folder is missing has no card. The tooltip of a folder name then gives their
number, and its menu has "Prune N missing worktrees", as `git worktree prune`. A locked worktree
stays.

### New branch
Right-click a commit in the graph, then "Create branch…", and write the name of the branch. The branch
starts at this commit. No worktree changes: double-click the branch to switch to it. A name that a
branch already has is refused.

### Reset a branch
Right-click a commit in the graph, then "Reset branch to here", and choose a local branch. The
branch moves to this commit, as `git reset --soft`: the files and the index of its worktree stay,
and the changes of the old commits show as staged. No file is lost. The notification gives the old
commit: `git reset --soft <old commit>` in the worktree undoes the reset.

The reset is refused when the branch moved after the dialog opened, or when a merge or a rebase is in
progress in its worktree.

### Settings
Right-click a local branch, in the sidebar or on its label in the graph:

- "Rename…" changes its name. Its upstream and the remote branch stay the same.
- "Set upstream…" chooses the remote branch that `git pull` and `git push` use. It can be a branch
  that does not exist yet, such as `origin/feat-x`. An empty field removes the upstream.

Right-click a project, then "Remote origin…", to change the URL of `origin` or to create it. gitkree
does not test the URL, and a separate push URL (`pushurl`) stays the same. Fetch then, to
get the branches of the new repository.

### Delete a branch
Right-click a local branch, in the sidebar or on its label in the graph, then "Delete branch". It
deletes the branch and its settings, such as its upstream.

- A branch whose commits are all in the HEAD of the main worktree, or in its upstream, goes at once.
- A branch with commits of its own asks for a confirmation first, with their number.

The notification gives the last commit of the branch: `git branch <name> <commit>` brings it back.
gitkree refuses the deletion, and changes nothing, when a worktree has the branch, or when a rebase
or a bisect of the branch is in progress. A remote branch cannot be deleted: that is a push.

### Fetch
Click "Fetch", on the right of the title "Remote", to get the new commits of `origin`. It runs
`git fetch --prune origin`: the remote branches that the server does not have any more go away. Your
local branches, your tags and your files stay. A notification gives the result, and the graph changes.

The fetch needs the `git` program. It uses your SSH config, your SSH agent and your credential helpers.
gitkree cannot ask for a password: when git needs one, the fetch stops with the error of git.

- A key with a passphrase must be in your SSH agent (`ssh-add`).
- For a new server, run `git fetch` one time in a terminal, to accept its key.

### Rebase
Right-click a local branch, then "Rebase onto…", and choose the other branch. gitkree tells how many
commits it will write again, and warns when they are already pushed. Click "Rebase" to confirm.

The branch and its files change only when all the commits apply. With a conflict, nothing changes, and
a notification gives the commit and the files: do this rebase with git.

gitkree refuses the rebase when:

- the worktree of the branch has changes that are not committed, or new files;
- a merge, a rebase or another operation of git is not finished;
- the branch has merge commits;
- `commit.gpgsign` is on: gitkree does not sign;
- the worktree of the branch has a sparse checkout, or uses a filter of files such as Git LFS.

The notification gives the old last commit of the branch. To undo the rebase, go to the worktree of the
branch, then run `git reset --hard <old commit>`.

### Rebase on main and land in main
A linked worktree card with a branch has two buttons, with the name of the branch of the main
worktree, such as `main`:

- **Rebase on main** opens the rebase dialog with `main` chosen. It is off when the branch has all
  the commits of `main`.
- **Land in main** moves `main` forward to the branch, as `git merge --ff-only`, and the files of the
  main worktree follow. The notification gives the old commit of `main`. It is off when `main` has
  commits that the branch does not have: rebase on main first. It is refused when the main
  worktree has changes that are not committed. gitkree never makes a merge commit.

### Drag a commit or a worktree onto a worktree
- **A commit of the graph** dragged onto a worktree card is applied on its branch, as
  `git cherry-pick`. The new commit keeps the author and the message. The notification gives the
  old commit of the branch: `git reset --hard <old commit>` in the worktree undoes it. A worktree
  without a branch does not accept a commit.
- **The branch of a worktree card** dragged onto a different card opens the rebase dialog, with the
  branch of the other card chosen.

A card lights up only when it accepts the drop. gitkree refuses the cherry-pick, and changes nothing,
when the branch has the changes already, when the commit is a merge or the first commit, when it has
a conflict, or for a reason of the rebase above.

### Graph
The graph shows the history in topological order. A merge is a hollow circle.

The main branch is always in the first lane on the left: the default branch of `origin`, else
`main`, else `master`. Its first parents stay in this lane, and the other branches join it.

On the left of the lanes, a label shows the branches of each commit: blue for a local branch,
gray for a remote branch (`origin/…`). The labels have the same icons as the
sidebar, and a tag label has a tag icon. The branch labels are aligned on the left and have the same
width (180 px): a long name ends with "…". When a commit has more than one branch, the row shows the first branch (a local one if
possible), and on its right a label `+N` with the number of the other branches. Put the mouse on
the row to see all the branches in a column.

On the right of the lanes, discreet gray-beige labels show the tags, before the message, in the same way:
the first tag and a label `+N`. The tag labels are narrower (100 px). Put the mouse on the row to see all the tags in a column.

The main branch is gray. The other commits have the color of their closest branch: the first branch
above them in their lane. So the commits that two branches share have the color of the branch that
stops lower, and the commits that a branch has in more have its color. A branch has the same color
in the sidebar.

A ring around a commit marks the last commit of a worktree.

A thin line with a text on its right, such as "1 day ago", shows the age of the commits below it. See
[the ages](../design/feature/time-marks.md#ages).

At the top, a row "Uncommitted changes (n)" shows each worktree with changes that are not committed.
Its dashed line goes to the last commit of the worktree.

The message of a commit is followed by the start of its description, in gray.

### Details
Select a commit to see its short id, its full message, its author, its committer, its co-authors and
its parents. The id of the commit is on the left of the first line, and the ids of its parents are on
the right, each with an arrow. Click the id to copy the full id, and hover it to see the full id.
Click a parent to go to it. Drag the line below the description to change its height. Hover a name to see its email, and
`+n` to see the other co-authors. "Worktrees" lists the
worktrees whose HEAD contains the commit. Hover a worktree to see its folder.

"Files" lists the files that the commit changes, compared to its first parent: a plus is
added, a minus is deleted, a pencil is modified, and an arrow is renamed (`old → new`).

Click a file to see its diff in place of the graph, and click another file to see the next one. The
cross, `Esc` or a second click on the file hides the diff, and the file stays selected. The rows icon shows the unified diff, and
the columns icon puts the old text on the left and the new one on the right. The pilcrow (¶) hides
the whitespace changes and the blank lines; click it again to show them. The icon with two arrows
shows all the lines of the file; click it again to see only the lines near the changes.

Click "Uncommitted changes" to see the files of the worktree that are not committed, in two lists:
"Staged" (the index compared to the last commit) and "Not staged" (the disk compared to the index,
with the new files). Click a file to see its diff. A file that is staged, then changed again, is in
the two lists.

The ⊕ button of a file in "Not staged" stages it, and the ⊖ button of a file in "Staged" unstages it.
"Stage all" and "Unstage all", next to the title of a list, move all its files. Only the index
changes: the files on the disk stay. A file with a filter driver, such as Git LFS, is refused: stage
it with git.

### Commit
Write the message under the list "Staged", then click "Commit" or press Ctrl+Enter. The commit has only
the staged files. It needs the `git` program: your hooks run, and git signs if your config asks for it.

- When a hook fails or git cannot sign, the messages show under the button, and your text stays.
- A worktree without a branch, or with a merge or a rebase in progress, gets no commit.
- A staged submodule is refused, because the lists do not show the submodules: commit it with git.
- If a hook does not find a tool, start gitkree from a terminal: the hook gets the `PATH` of the app.
- The text is lost when you close the app.

### Keyboard

| Key | Action |
|---|---|
| ↑ / ↓ | Select the row before or after in the graph. |
| ← / → | Select the file before or after in the details. A shown diff follows the file. |
| Enter | Show the diff of the selected file, or hide it. |
| Esc | Hide the diff. The file stays selected. |

In the uncommitted changes, → goes from the last staged file to the first file that is not staged.
The keys do nothing when a menu or a dialog is open.

### Footer
The line at the bottom of the window shows the active project, the branch of its main worktree
("detached HEAD" without a branch) and the number of its commits. Its folder is on the right: click
it to open it in the file manager, or right-click it, then "Copy path".

### Notifications
A card at the bottom right gives the result of an action, such as a switch. It shows the name of the
project, and an error in red. A bar shows the time that is left: 5 s, or 10 s for an error. Put the
mouse on the card to stop the time. The next notification comes at the same place, at its turn.

### Refresh
The app refreshes when the refs, HEAD, the index or the list of the worktrees change. It reads the
files of the worktrees every 5 seconds, when the window has the focus. When a
project shows an error, correct the cause, then click "Retry" below the error.
