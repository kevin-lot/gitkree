# Look
- Status: applied

`theme.rs` gives the font, the grays, the spaces and the corners. New code takes them from there.

- The font is Inter, in two weights. The app contains it.
- **Four spaces** between the parts: 4, 8, 16 and 24 px. The graph and the diff keep their own sizes, to show
  as many commits and as much code as possible.
- The corners of a dialog are round (12 px), and the ones of a menu are almost square (4 px).
- **Four palettes**: light and dark, each one with a normal and a high contrast. A new gray goes in the four.
  The page and the texts have no pure black and no pure white: it is too much contrast for the user.
- **A fixed color** of a text or of an icon must be readable in the light and in the dark mode. It goes
  through `theme::readable`, `theme::contrasted`, `theme::ink` or `theme::tint`, or it has one value for each
  palette, as the branches and [the code](code-colors.md). Tests check the contrast of the grays and of the
  branches.

## The sidebar and the graph

- Only the titles of the projects have a background: the user sees where a project starts. The titles of the
  sections are small and gray, without an icon.
- The content of a project is not indented, and no arrow shows before its title: the names keep their space.
- Not a card for each worktree and each remote: too many borders in a narrow sidebar. Not a space between the
  projects: it takes height.
- The color of a branch is in the graph and in its dot, so the labels have no background. Not a graph in gray
  and white only: two lines side by side are difficult to follow. Not a color from the name of the branch
  only: two names can get the same one.
- The words of the sidebar, of a drag and of the lists of files have no capital letter, such as "fetch". The
  menus, the dialogs and "Folders…" have one.
- egui saves the width of a panel with an id that changes with the version of Rust. `side_panel.rs` saves it
  for the app.
