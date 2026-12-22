# 0021. The look of the app
- Date: 2026-12-22
- Status: accepted

## Context
The app had the font and the colors of egui. The active project was bright blue, each name had the color of its
branch, and all the buttons had a frame: nothing stood out. The three zones of a drop were over the graph
([0017](0017-act-on-a-branch-with-a-drag.md)): on a touchpad, the path from the sidebar was long.

## Decision

### Text and colors
- The font is Inter, in two weights. The app contains its files, with their license (OFL 1.1).
- The name of a worktree stands out: it is in the strong weight, and it is not underlined. The names of the
  branches are gray.
- The color of a branch is a dot before its name. In the graph, it is a soft background for the label of a
  local branch. The labels of the remote branches and of the tags are gray.
- The active project has a soft blue background.
- The cards are a little lighter than the page.
- Each remote has its card, with its name as the title. One card for all the remote branches mixed
  `origin/feat/cart` and `fork/feat/cart`.

### Buttons and dialogs
- "Fetch", "Add repository…" and the gear have no frame: only the pointer shows their background.
- The dialogs have a larger margin around their text.
- The trash icon of a linked worktree always shows, in gray. Under the pointer it becomes "remove…" in red.
- The words of a row have no capital letter: "push", "pull", "force push…", "remove…", "switch". The "…" tells
  that a confirmation follows.

### The buttons of a drop
- They replace the "Three zones over the graph" of 0017. "New branch", "New worktree" and "Delete branch" are
  side by side in the sidebar, under the remote branches. They show only during the drag of a branch.
- When the list is longer than the window, they stay at the bottom of the sidebar.
- A button that is off is gray. Its reason shows under the buttons when the pointer is on it.

## Other options
- The buttons in a column: the last one is too far for a touchpad.
- The font of the system: the app looks different on each computer.

## Consequences
- The colors, the fonts and the margins are in `theme.rs`. New code takes them from there.
- A text on a soft background uses `theme::ink`: a test checks its contrast in the dark and in the light mode.
- The files of Inter do not have its private characters: the icons of Phosphor use the same ones.
- The binary is about 600 KB larger.
