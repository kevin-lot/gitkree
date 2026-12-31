# Window
- Date: 2026-12-24
- Status: accepted

## Context
The user must know which project is active, what the last action did, and how to do it with git.

## Feature

### Menu
Each system shows the same commands in its own way.

| System | Where |
|---|---|
| Linux | The button with three lines, at the [bottom of the sidebar](sidebar.md#bottom), opens one menu. |
| macOS | The menu bar of the system. "Quit" is in the menu "Gitkree", and the zoom is in the menu "View". |

| Command | Shortcut (Cmd on macOS) |
|---|---|
| Zoom in | Ctrl+Plus |
| Zoom out | Ctrl+Minus |
| Reset zoom | Ctrl+0 |
| Quit | Ctrl+Q |

- The menu "Gitkree" also has the usual commands of macOS, such as "About" and "Hide".
- The zoom changes the size of all the window by 10 %: the texts, the icons and the rows. A change of the font alone
  would cut the texts, because the rows have a fixed height.
- "Reset zoom" always goes back to 100 %. The app keeps the zoom when it starts again.
- "Quit" does the same as the button that closes the window.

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
| Text | Sharp (the default), Smooth |

- Auto follows a change of the system at once. When the system gives no theme, Auto is dark.
- Sharp puts the lines of the letters on the pixels. Smooth keeps the shape of the font: on a screen with few pixels,
  Sharp makes the letters higher.
- A click on a choice shows it at once. "Save" keeps it. "Cancel" and Esc bring the old look back.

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
