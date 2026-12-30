# Window
- Date: 2026-12-24
- Status: accepted

## Context
The user must know which project is active, what the last action did, and how to do it with git.

## Feature

### Menus
A thin bar at the top has the menus, with the same form on Linux and on macOS.

| Menu | Command | Shortcut (Cmd on macOS) |
|---|---|---|
| file | quit | Ctrl+Q |
| view | zoom in | Ctrl+Plus |
| view | zoom out | Ctrl+Minus |
| view | reset zoom | Ctrl+0 |

- The zoom changes the size of all the window by 10 %: the texts, the icons and the rows. A change of the font alone
  would cut the texts, because the rows have a fixed height.
- "reset zoom" always goes back to 100 %. The app keeps the zoom when it starts again.
- "quit" does the same as the button that closes the window.

### Footer
A thin line at the bottom shows the active project.

- On the left: its name, the branch of the main worktree, the number of the commits, and its folder. A click opens the
  folder in the file manager. A right-click has "Copy path".
- On the right: the last `git` command of the project. A click copies the full command.
- The tooltip of the command tells "run by git", or "equivalent command: gitkree did it with libgit2".
- An action with more than one command shows the last one, and `+1` for the others.
- A command that failed also shows. The equivalent of a refused action does not show.

### Notifications
A notification is a card at the bottom right, with the name of the project and the text. An error is red.

| Kind | Time on the screen |
|---|---|
| Information | 5 s |
| Error, or a card with "undo" | 10 s |

- The pointer on the card stops the time.
- One card shows at a time. The next one waits for its end.
- An action gives no notification when it starts: the user knows it.

### Theme
The gear opens the options.

| List | Choices |
|---|---|
| Theme | Auto (the default), Light, Dark |
| Contrast | Normal (the default), High |

- Auto follows a change of the system at once. When the system gives no theme, Auto is dark.
- A click on a choice shows the theme at once. "Save" keeps it. "Cancel" and Esc bring the old theme back.

### Commits
The options have the largest number of commits that each project loads. Each choice shows the memory and the time of a
project of this size. The values are not exact, and a smaller project takes less.

| Commits | Memory | Time |
|---|---|---|
| 20 000 | 50 MB | 0.5 s |
| 100 000 (the default) | 200 MB | 1 s |
| 1 000 000 | 1.5 GB | 10 s |

"Save" loads the projects again when the number changes. The footer shows "(limited)" when a project has more commits.

## Examples
Good: two switches are refused one after the other. The first refusal shows for 10 s, then the second one takes its
place for 10 s.

Bad: the footer shows the branch of the selected worktree. The user cannot know the branch of the main worktree, which
is the one that a double-click changes.
