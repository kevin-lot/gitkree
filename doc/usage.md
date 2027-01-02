# Usage

## Start the app

```bash
gitkree                      # opens the app with the saved projects
gitkree ~/dev                # offers to add the folder that has your repositories
gitkree ~/dev/my-repo        # opens a repository of the list
gitkree --dump ~/dev/my-repo # no UI: writes the worktrees, the branches and 50 commits of the graph
gitkree --version            # no UI: writes the version
```

Click "Folders…", or drag a folder into the window, to choose the folders that have your repositories. gitkree shows
each repository that is directly in one of them: for `~/dev/my-repo`, add `~/dev`. A new repository shows when you come
back to the window.

The gear opens the options: the theme, the look of the text, the number of commits to load, and the folder of
the new worktrees.

The menu changes the size of all the window, with Ctrl+Plus, Ctrl+Minus and Ctrl+0, and quits the app, with Ctrl+Q
(Cmd on macOS). On Linux, the button with three lines at the bottom of the sidebar opens it. On macOS, it is in the menu
bar.

## Read the window

- `↑ 2` is the number of commits to push, and `↓ 5` the number to pull, since the last fetch. A pencil gives the number
  of files that are not committed.
- With a project on GitHub, `#42` shows on a pushed branch under the pointer: its pull request. `PR` tells that it has
  none. They need one "fetch" the first time.
- The main branch is gray, and always on the left of the graph. The other branches have a color. The branch of a
  worktree has a frame and a thick line.
- Put the pointer on a branch of the sidebar: its history stays lit in the graph, and the other commits are pale.
- Click a branch to see its last commit, a commit to see its files, and a file to see its diff.
- Press Ctrl+P (Cmd on macOS), and write a part of the name of a project: the list shows only the projects that have it,
  also the hidden ones. Enter opens the first one, and Esc brings the full list back.
- Click the magnifier over the graph, or press Ctrl+F, to find a commit: a word of its message, a name, the start of its
  id, a branch or a tag. Enter goes to the next one.
- Click the clock over a diff to see the commits that change the file. Click one of them to see its diff.
- Click the person over a diff to see the commit that wrote each line. Click its title to see its diff.
- Click ↵ over a diff to continue the long lines below, without a horizontal scroll.
- Click the arrow over the diff of a change that is not committed to open the file in IntelliJ IDEA (Linux).
- The line at the bottom shows the `git` command of the last action. Click it to copy it.

## Drag

Each place that accepts the drop shows what it does. A gray button gives the reason under the pointer. Esc stops the
drag. In the sidebar, a grip under the pointer shows what you can drag. Near the top or the bottom of the sidebar, the
drag scrolls it.

| Drag | Drop on | Result |
|---|---|---|
| A branch | The title of a worktree | This worktree switches to the branch. |
| A local branch | A different branch | A rebase onto this branch. |
| A branch | "new branch", "new worktree" | A new branch, or a new worktree for the branch. |
| A local branch | "rename", "set upstream" | A new name, or a new upstream. |
| A branch | "delete branch" | The deletion of the branch, also on its remote. |
| Commits of the graph | A local branch | A cherry-pick, the oldest commit first. |
| One commit of the graph | "new branch", "new worktree", "new tag" | A new branch, worktree or tag at this commit. The tag goes on `origin`. |
| One commit that has a tag | "delete tag" | The deletion of the tag, also on `origin`. |
| The title of a linked worktree | "remove worktree" | The worktree goes away, and its branch stays. |
| A stash | The title of a worktree | The worktree gets the changes, and the stash stays. |
| A stash | "drop stash" | The deletion of the stash. |
| The title "branches" | "edit url" | A new URL for `origin`. |
| The title of a project | A different place | A new order of the projects. |

To move `main` forward to a branch that is done, drag `main` onto this branch. gitkree never makes a merge commit.

## Click

| Gesture | Result |
|---|---|
| Double-click a branch of the sidebar | The main worktree switches to it. A remote branch gives its local branch. |
| Click `↑ 2` or `↓ 5` | A push or a pull. The word under the pointer tells what the click does. |
| Click `#42` or `PR` | The pull request of the branch in the browser, or the page that creates it. |
| Click "hide" on the title of a project | The project leaves the list. Click "1 hidden" at the end of the list, then "show", to bring it back. |
| Click "fetch" | The new commits of all the remotes, and the tags of `origin`. A local tag that `origin` does not have is deleted. |
| Right-click a commit | Move it, revert it, or reset its branch to it. The files stay, as with `git reset --soft`. |
| Ctrl+click or Shift+click commits | Select several commits: their common diff, and "Squash" with a right-click. |
| Click the title of a commit | Change its message. Ctrl+Enter saves it. |
| Click "Uncommitted changes" | Stage the files, then commit them with Ctrl+Enter. "amend" changes the last commit. "Stash" puts the staged files aside. |
| Click the arrow at the end of a file that is not staged | Discard its changes, or delete a new file. A dialog asks first: there is no undo. "discard all" does it for all the files that are not staged. |
| Click a stash | Its files. |

The notification of a change of the history has an "undo".

## When gitkree refuses

Nothing changes after a refusal. The usual reasons:

- **Files that are not committed**: a switch or a pull that would lose them, a rebase, a cherry-pick, a change of the
  history, or the removal of a worktree.
- **A conflict**: a rebase, a cherry-pick, a revert and a stash can start anyway. Resolve the files in your
  IDE, click ⊕ on each one, then click "Continue". "Abort" puts things back. For the other actions, use git.
- **An operation in progress**: finish the merge, the rebase or the bisect with git.
- **A branch in two worktrees**: git permits a branch in one worktree only.
- **A signature**: with `commit.gpgsign`, git signs all the new commits, with GPG or SSH. It must find your key.
- **A sparse checkout, or a filter such as Git LFS**: use git.

The other limits are in [the limits](../design/limits.md).

## Remotes and hooks

gitkree fetches the open project by itself, when it opens and then every 5 minutes, while its window has the focus. An
error of this fetch does not show: click "fetch" to see it.

The fetch, the push, the commit and the stash use the `git` program, with your SSH config, your credentials, your
hooks and your signature. gitkree cannot ask for a password:

- A key with a passphrase must be in your SSH agent (`ssh-add`).
- For a new server, run `git fetch` one time in a terminal, to accept its key.
- For a new branch, run `git push -u origin <branch>` one time: a branch without an upstream has no arrow.
- If a hook does not find a tool, start gitkree from a terminal: the hook gets the `PATH` of the app.

## Keyboard

| Key | Action |
|---|---|
| ↑ / ↓ | Select the row before or after in the graph, or in the history of a file. |
| ← / → | Select the file before or after. A shown diff follows the file. |
| Enter | Show the diff of the selected file, or hide it. |
| Esc | Hide the diff. |
