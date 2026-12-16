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
| Left | The folder icon and the name of the project. |
| Left | The branch icon and the branch of the main worktree: "detached HEAD" without a branch, "no commit" in a repository without a commit. |
| Left | The number of commits, and "(limited to N)" when the history is cut. |
| Right | The folder of the project. A long path is cut with "…". |

- The parts on the left have a "·" between them.
- The text is small and gray.
- Without a project that is ready, the line is empty and keeps its height.
- The toolbar keeps only the button "Add repository…".
- A [notification](notifications.md) card stays above the footer.
- The footer can get more information later, such as the state of the worker.

## Examples
Good: the user switches the main worktree to `feat/x`. After the load, the footer shows
`gitkree · feat/x · 1284 commits` and its folder on the right.

Bad: the footer shows the branch of the selected worktree. The user then cannot know the branch of the
main worktree, which is the one that the switch changes.
