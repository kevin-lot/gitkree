# Footer
- Date: 2026-12-16
- Status: accepted

## Context
The toolbar showed the name of the active project and the number of its commits, next to the button
"Add repository…". The user did not see on which branch the main worktree is, and the toolbar is not
a good place for the information about the project.

## Feature
A thin line at the bottom of the window, over its full width, shows the active project.

| Place | Content |
|---|---|
| Left | The name of the project. |
| Left | The branch of the main worktree: "detached HEAD" without a branch, "no commit" in a repository without a commit. |
| Left | The number of commits, and "(limited to N)" when the history is cut. |
| Left | The folder of the project, as a link. A long path is cut with "…". |
| Right | The last `git` command of the project, with the copy icon after it. |

- The parts on the left have a "·" between them.
- With a command, the folder takes half of the free space at most.
- The text is gray, with the size of the other texts.
- Without a project that is ready, the line is empty and keeps its height.
- The button "Add repository…" is not here: it is at the top of the [sidebar](sidebar-items.md).

### Last git command
The footer shows the last command of the active project, such as `git push origin feat/cart`. The reason is in
[0024](../decision/0024-show-the-last-git-command.md).

- The text is short: without the folder and the options for the app. A long command is cut with "…".
- An action with more than one command shows the last one, and `+1` for the others. A pull shows its `git merge`,
  and its `git fetch` is in the tooltip.
- The tooltip shows each full command, and under it "run by git" or "equivalent command: gitkree did it with
  libgit2".
- A command of more than 12 lines in the tooltip is cut with "…": a tooltip cannot scroll.
- The pointer underlines the command. A click on the command or on its icon copies the full commands, with `&&`
  between them. They work in any folder. It is the same element as the short id in the
  [details](commit-details.md): see [0041](../decision/0041-one-element-for-a-text-to-copy.md).
- A command that ran also shows when it failed. The equivalent of a refused action does not show.
- Nothing shows before the first action. The app does not save the commands.
- The message of a commit goes to `git` through its input. The command shows it with `--message`.
- The commands of the background, such as the read of the worktrees, do not show.

### Folder
The folder is a link: when the pointer is on it, the pointer is a hand and a line is
under the path ([0049](../decision/0049-one-element-for-a-text-to-click.md)). The tooltip has the full path.

| Action | Result |
|---|---|
| Click | The file manager of the system opens the folder. The app does not wait for it. |
| Right-click | A menu with "Copy path". The path goes to the clipboard, and an information notification tells it. |

- An error to open the folder is an error notification, and a line in the log.
- The projects and the worktrees of the sidebar have no "Open folder" menu: the footer is the one
  place to open a folder.
- A [notification](notifications.md) card stays above the footer.
- The footer can get more information later, such as the state of the worker.

## Examples
Good: the user switches the main worktree to `feat/x`. After the load, the footer shows
`gitkree · feat/x · 1284 commits`, then its folder.

Good: the user clicks the folder in the footer: the file manager opens it.

Bad: the footer shows the branch of the selected worktree. The user then cannot know the branch of the
main worktree, which is the one that the switch changes.
