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
| Right | The folder of the project, as a link. A long path is cut with "…". |

- The parts on the left have a "·" between them.
- The text is gray, with the size of the other texts.
- Without a project that is ready, the line is empty and keeps its height.
- The button "Add repository…" is not here: it is at the bottom of the [sidebar](sidebar-items.md).

### Folder
The folder on the right is a link: when the pointer is on it, the pointer is a hand and a line is
under the path.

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
`gitkree · feat/x · 1284 commits` and its folder on the right.

Good: the user clicks the folder in the footer: the file manager opens it.

Bad: the footer shows the branch of the selected worktree. The user then cannot know the branch of the
main worktree, which is the one that the switch changes.
