# 0065. The look of the app
- Date: 2026-12-26
- Status: accepted

## Context
The app had the font, the colors and the spaces of egui. Each file had its own sizes, and nothing stood out.
This decision replaces 0058: the title of a worktree had a background, and the one of a closed project had none. The
user did not see where a project starts.

## Decision
- The font is Inter, in two weights. The app contains it.
- **In the sidebar, only the titles of the projects have a background**: blue for the open project, gray for the others.
- **The names of the branches stand out.** The titles of the sections are small and gray, without an icon and without a
  background. Nothing is indented: the names keep their space.
- **The color of a branch is in the graph and in its dot.** The labels have no background. The branches of the worktrees
  have a frame and a thick line.
- **Four spaces**: 4, 8, 16 and 24 px. The rows of the graph and the lines of a diff keep their own sizes, to show as
  many commits and as much code as possible.
- The corners of a dialog are round (12 px), and the ones of a menu are almost square (4 px).
- **Four palettes**: light and dark, each one with a normal and a high contrast. No pure black and no pure white for the
  page and the texts: it is too much contrast for the user.
- The words of the sidebar, of a drag and of the lists of files have no capital letter, such as "fetch". The menus, the
  dialogs and "Add repository…" have one.

## Other options
- A graph in gray and white only: two lines side by side are difficult to follow.
- A color from the name of the branch only: two names can get the same one.
- One card for each worktree and each remote: too many borders in a narrow sidebar.
- An arrow on each project, and its content indented: the names lose space.
- A space between the projects: it takes height, and the titles of the worktrees still stand out.

## Consequences
- New code takes its colors, its spaces and its corners from `theme.rs`: no number in the other files.
- A new gray goes in the four palettes. A fixed color goes through `theme::readable` or `theme::contrasted`. A test
  checks the contrast.
- egui saves the width of a panel with an id that changes with the version of Rust. `side_panel.rs` saves it for the
  app.
