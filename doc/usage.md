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

To add a repository, click "Add repository…" at the top of the sidebar, or drag a folder into the
window. If the folder is a linked worktree, gitkree finds its main repository.

The app saves the projects every 30 seconds, and when it stops.

## The window

### Sidebar
The sidebar is an accordion: click the title of a project to open it, and the others close. The active
project is always open, in a frame. A line separates its parts:

1. **The main worktree.** The name of its folder, then its branch.
2. **The linked worktrees.** One part for each of them, with a link icon before the name.
3. **local branches**, with a laptop icon: the ones that are checked out in no worktree.
4. **The remotes.** One part for each remote that has a branch, `origin` first: a cloud icon and the name of
   the remote, then its branches.

A branch can be in one worktree only, and a worktree has one branch at a time. A worktree without a
branch shows "detached at <id>" in orange.

On the right of a branch:

- a pencil and a number: the files of the worktree that are not committed;
- `↑ 2`: the commits to push;
- `↓ 5`: the commits to pull.

A count of zero does not show. The arrows compare the branch with its upstream, as it was at the last
[fetch](#fetch). Hover the branch of a linked worktree to see its distance to the main worktree.

The dot of an item has the color of its branch in the graph. Click an item to see its last commit: the graph
scrolls to it, and the details show it. Hover the name of a worktree to see its folder.

In the graph, a link is a branch that is checked out in a linked worktree, and a cloud is a remote
branch.

To change the order of the projects, drag the title of a project up or down: a blue line shows its new place.

The sidebar becomes wider by itself to show the names of the active project, up to 520 px. Drag its
border to make it wider. The app keeps the width of the sidebar and of the details.

### Theme
Click the gear at the top of the sidebar, then choose a `Theme`: `Auto`, `Light` or `Dark`. `Auto` follows the theme
of the system. For stronger lines and texts, put `Contrast` on `High`. A click shows the theme at once: click `Save` to
keep it. On Linux, `Auto` needs the XDG desktop portal, which GNOME and KDE have. Without it, the app is dark.

### Drag a branch
Drag a branch of the sidebar. Each place that accepts it shows what the drop does:

| Drop on | Result |
|---|---|
| The name of a worktree: "switch" | The worktree [switches](#switch) to the branch. |
| The name of a branch: "rebase onto" | The [rebase](#rebase) dialog opens. |
| "new branch", under the branches | A [new branch](#new-branch) from the dragged one. |
| "new worktree", under the branches | A [new worktree](#new-worktree) for the branch. |
| "rename", under the branches | A dialog for the [name](#settings) of the branch. |
| "set upstream", under the branches | A dialog for the [upstream](#settings) of the branch. |
| "delete branch", under the branches | The [deletion](#delete-a-branch) of the branch, after a confirmation. |
| "delete branch", with a branch of a remote | The [deletion](#delete-a-branch-of-a-remote) on the remote, after a confirmation. |

A branch of a remote has no "rename" and no "set upstream".

A place that shows no text does not accept the branch. Put the
pointer on a gray button to see why: a branch can be in one
worktree only. Press Esc to stop the drag.

### Switch
Double-click a branch, in the sidebar or on its label in the graph, to switch the main worktree to
it. A remote branch such as `origin/feat-x` gives the local branch `feat-x`, and gitkree creates it
when it does not exist. A notification gives the result.

To switch a different worktree, drag the branch onto the name of this worktree: see
[drag a branch](#drag-a-branch).

gitkree refuses the switch, and changes nothing, when:

- another worktree has the branch: gitkree then selects this worktree;
- the switch would lose a change that is not committed: the message names the files;
- a merge, a rebase or another operation of git is not finished;
- the repository has a sparse checkout, or uses a filter of files such as Git LFS in its
  `.gitattributes`: use git.

### New worktree
Drag a branch onto "new worktree", and write the name of the worktree. The dialog shows the full path. It is
refused when the folder exists.

The folder is `../.worktrees/{project}/{branch}`, from the folder of the project. To change it for all the projects,
click the gear at the top of the sidebar, and write a different pattern in "Worktrees folder":

| Pattern | Folder for `feat/cart` of `~/dev/shop` |
|---|---|
| `../.worktrees/{project}/{branch}` | `~/dev/.worktrees/shop/feat-cart` |
| `../.worktrees/{project}-{branch}` | `~/dev/.worktrees/shop-feat-cart` |
| `~/trees/{project}/{branch}` | `~/trees/shop/feat-cart` |

`{branch}` is necessary. The options show an example during the typing.

You can also drag a commit of the graph onto "new worktree", over the graph. Write the name of a new branch: it starts at this commit,
and the folder gets its name, with `-` in place of `/`.

### Remove a worktree
Drag the name of a linked worktree onto "remove worktree", under the branches, and confirm. gitkree
deletes the folder of the worktree, as `git worktree remove`. Its branch stays, with the local branches.
The main worktree cannot be removed.

The removal is refused, and changes nothing, when the worktree has changes that are not committed
(new files too), when it is locked (`git worktree lock`), or when it has an initialized submodule.

A worktree whose folder is missing does not show. The word "prune" and their number are then
on the right of the name of the main worktree. Click it to forget them, as `git worktree prune`. A locked worktree
stays.

### New branch
Drag a commit of the graph onto "new branch", over the graph, and write the name of the branch. The
branch starts at this commit. You can also drag a branch: the new one starts at its last commit. No worktree
changes: double-click the branch to switch to it. A name that a branch already has is refused.

### Change the commits of a branch
Right-click a commit in the graph. The menu shows the actions of `main` first. Each other branch of a worktree that has
the commit has one row: put the pointer on it to open its actions. A branch alone shows its actions at once.

- **Move up**, **Move down**: the commit changes its place with the next one or with the one before.
- **Reset to here…**: the branch goes back to this commit, as `git reset --soft`. The files stay, and the
  changes of the commits after it show as staged. No file is lost.
- **Revert…**: a new commit does the opposite of this one, as `git revert`.

To change the message, click the pencil on the right of the title of the commit. Write the text, then click "Save" or
press Ctrl+Enter.

To make one commit of several ones, select them with Ctrl+click, or click the first one and Shift+click the last one.
Then right-click one of them: "Squash N commits…". They must follow each other in the branch.

An action that is not possible does not show, for example when a merge is after the commit. A dialog warns you
when a remote has the commits: the next push is then a [force push](#push).

The notification has the button "undo": the branch goes back to its old commit.

gitkree refuses the change, and changes nothing, when it has a conflict, when the two commits of a move change the same
lines, or for a reason of the [rebase](#rebase) below. A reset is refused only when the branch moved after the
dialog opened, or when a merge or a rebase is in progress in its worktree.

### Create a tag
Drag a commit of the graph onto "new tag", over the graph, and write its name. Choose a remote to push the tag to it,
as `git push origin v1.2.0`. The tag is lightweight. A name that a tag already has is refused.

### Settings
Drag a local branch of the sidebar onto a gray button under the branches:

- "rename" changes its name. Its upstream and the remote branch stay the same.
- "set upstream" chooses the remote branch that `git pull` and `git push` use. It can be a branch
  that does not exist yet, such as `origin/feat-x`. An empty field removes the upstream.

Drag the title of `origin` onto "edit url", under the branches, to change its URL. A project without `origin` has the word
"add origin" on its line. gitkree does not test the URL, and a separate push URL (`pushurl`) stays the same. Fetch
then, to get the branches of the new repository.

To take a project out of the list, open it, hover its name, then click "remove". Its folder stays.

### Delete a branch
Drag a local branch onto "delete branch" and confirm. It deletes the branch and its
settings, such as its upstream. The confirmation gives the number of the commits that are not in the HEAD
of the main worktree or in the upstream of the branch. After a squash merge, it tells that the main worktree has the
changes.

The notification gives the last commit of the branch: `git branch <name> <commit>` brings it back.
gitkree refuses the deletion, and changes nothing, when a worktree has the branch, or when a rebase
or a bisect of the branch is in progress.

### Delete a branch of a remote
Drag a branch of `origin`, or of a different remote, onto "delete branch". The branch goes away for the whole
team, and its open pull request closes. The dialog gives the number of the commits that no other branch of the
remote has. Type the name of the branch, then click "Delete on origin".

The dialog [fetches](#fetch) the remote first. Your local branch stays. The notification gives the command that
brings the branch back. gitkree refuses the deletion, and changes nothing, for the main branch, or when a person pushed on the branch since this
fetch.

### Fetch
Click "fetch", on the right of the name of the project, to get the new commits of all the remotes, as
`git fetch --all --prune`. The remote branches that the server does not have any more go away. Your
local branches, your tags and your files stay. A notification gives the result, and the graph changes.

The fetch needs the `git` program. It uses your SSH config, your SSH agent and your credential helpers.
gitkree cannot ask for a password: when git needs one, the fetch stops with the error of git.

- A key with a passphrase must be in your SSH agent (`ssh-add`).
- For a new server, run `git fetch` one time in a terminal, to accept its key.

### Pull
Hover `↓ 5`, on the right of a local branch: it becomes "pull". Click it to get the new commits of its
upstream. gitkree [fetches](#fetch) the remote of the upstream first.

- **The branch has no commit of its own**: it moves forward, with the files of its worktree. Your changes
  that are not committed stay. When the pull would lose one of them, it is refused and nothing changes.
- **The branch has commits of its own** (`↑ 2 ↓ 5`): the [rebase](#rebase) dialog opens. Click "Rebase" to
  confirm.

The notification gives the old commit of the branch.

### Push
Hover `↑ 2`, on the right of a local branch: a word tells what a click does.

- **push**: the commits go to the upstream, on `origin` or on a different remote.
- **pull first**: the upstream has commits that the branch does not have. The click [pulls](#pull) them.
- **force push…**: you wrote pushed commits again, for example with a [rebase](#rebase). A dialog tells how
  many commits the remote loses and gets. Click "Force push" to confirm. The server refuses it when a person
  pushed in the meantime. The main branch has no force push.

The hook `pre-push` runs in the worktree of the branch. As for a [fetch](#fetch), gitkree cannot ask for a
password. A branch without an upstream has no arrow: push it one time with `git push -u origin <branch>`.

### Rebase
Drag a local branch onto the name of the other branch, local or remote. gitkree tells how many commits it
will write again, and warns when they are already pushed. Click "Rebase" to confirm.

After a squash merge, the other branch already has the changes of some commits, or of all of them. gitkree finds them
and skips them: a rebase has no conflict with its own changes. The dialog shows the skipped commits with a line
through them. When you changed the files during the squash merge, gitkree may not find them.

The branch and its files change only when all the commits apply. With a conflict, nothing changes, and
a notification gives the commit and the files: do this rebase with git.

gitkree refuses the rebase when:

- the worktree of the branch has changes that are not committed, or new files;
- a merge, a rebase or another operation of git is not finished;
- the branch has merge commits;
- `commit.gpgsign` is on and the branch has commits to write again: gitkree does not sign;
- the worktree of the branch has a sparse checkout, or uses a filter of files such as Git LFS.

The notification gives the old last commit of the branch, and its button "undo" puts the branch back.

### Move the main branch forward
When the work of a branch such as `feat/cart` is done, rebase `main` onto it: drag `main` onto
`feat/cart`. When `main` has no commit of its own, it only moves forward, as
`git merge --ff-only`. The dialog tells it before you confirm. gitkree never makes a merge commit.

### Drag commits onto a branch
Drag a commit of the graph onto a local branch of the sidebar to apply it on this branch, as `git cherry-pick`. When
you selected several commits, they all go, the oldest first. "cherry-pick" shows only on the branches that do not
have them. The new commits keep the author and the message. The notification has the button "undo".

gitkree refuses the cherry-pick, and changes nothing, when the branch has the changes already, when a
commit is a merge or the first commit, when one has a conflict, or for a reason of the rebase above.

### Graph
The graph shows the history in topological order. A merge is a hollow circle.
The first line gives the titles of the columns, and it stays when you scroll. During the drag of a commit,
the buttons "new branch", "new worktree" and "new tag" take its place.

The main branch is always in the first lane on the left: the default branch of `origin`, else
`main`, else `master`. Its first parents stay in this lane, and the other branches join it.

On the left of the lanes, a label shows the branches of each commit, in their color. A branch that a worktree has
is active: its label has a frame, and its line is thick. A long name ends with "…". When a commit has more than one
branch, the row shows one (the active one, else a local one), then `+N` with the number of the other ones. Put the
mouse on the row to see all the branches in a column.

The tags are underlined on the right of the row, in the same way: the first tag, then `+N`.

The main branch is gray. The other commits have the color of their closest branch: the first branch
above them in their lane. So the commits that two branches share have the color of the branch that
stops lower, and the commits that a branch has in more have its color. A branch has the same color
in the sidebar, and on its remotes.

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
the whitespace changes and the blank lines; click it again to show them. The icon with two squares
shows in gray the lines that only move to a different place of the file. The icon with two arrows
shows all the lines of the file; click it again to see only the lines near the changes.

Click "Uncommitted changes" to see the files of the worktree that are not committed, in two lists:
"Not staged" (the disk compared to the index, with the new files), then "Staged" (the index compared to
the last commit). Click a file to see its diff. A file that is staged, then changed again, is in
the two lists.

The ⊕ button of a file in "Not staged" stages it, and the ⊖ button of a file in "Staged" unstages it.
"stage all" and "unstage all", on the right of the title of a list, move all its files. Only the index
changes: the files on the disk stay. A file with a filter driver, such as Git LFS, is refused: stage
it with git.

### Changes of several commits
Select commits that follow each other: click the first one, then Shift+click the last one. The panel on the right shows
the files that they change together. Click a file to see one diff for all of them, as `git diff <parent of the first>
<last>`.

### Commit
Write the message above the lists, then click "Commit" or press Ctrl+Enter. The commit has only
the staged files, and the button is off without one. It needs the `git` program: your hooks run, and git signs if
your config asks for it.

- To add the staged files to the last commit, check "amend": the field gets its message. The notification has the
  button "undo". When a remote has the commit, the next push is a [force push](#push).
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

In the uncommitted changes, → goes from the last file that is not staged to the first staged file.
The keys do nothing when a menu or a dialog is open.

### Footer
The line at the bottom of the window shows the active project, the branch of its main worktree
("detached HEAD" without a branch), the number of its commits and its folder. Click the folder to open
it in the file manager, or right-click it, then "Copy path".

After an action, the right of the line shows its `git` command, such as `git push origin feat/cart`. Put the mouse on it to
see the full command, and click it to copy it. A very long command is cut there, but the copy has all of it. gitkree does some actions without the `git` program,
such as a switch or a rebase: the command is then the equivalent one, and the tooltip tells it.

### Notifications
A card at the bottom right gives the result of an action, such as a switch. It shows the name of the
project, and an error in red. A bar shows the time that is left: 5 s, or 10 s for an error. Put the
mouse on the card to stop the time. A card with the button "undo" stays 10 s. The next notification comes at the same place, at its turn.

### Refresh
The app refreshes when the refs, HEAD, the index or the list of the worktrees change. It reads the
files of the worktrees every 5 seconds, when the window has the focus. When a
project shows an error, correct the cause, then click "Retry" below the error.
