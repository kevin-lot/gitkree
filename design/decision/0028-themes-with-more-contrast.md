# 0028. Themes with more contrast
- Date: 2026-12-22
- Status: accepted

## Context
The light mode was too bright, and its lines, its buttons and its gray texts were difficult to see. The tags of the
graph were gray, so the user did not see them. The user also asked for themes with more contrast.

## Decision

### Themes
- The light theme has a gray page, not a white one. Its lines, its gray texts and its branches are darker.
- Three choices have more contrast: Auto contrast, Light contrast and Dark contrast. They are soft: no pure black and
  no pure white for the page and the texts.
- The contrast with the page, from 1 to 21:

| | Light | Light contrast | Dark | Dark contrast |
|---|---|---|---|---|
| Lines | 1.7 | 3.0 | 1.3 | 2.8 |
| Gray texts | 7.2 | 10.0 | 7.0 | 10.2 |

- egui has only a dark and a light style. `theme::choose` puts the colors of the choice in these two styles.

### Tags of the graph
- A tag has the color of the messages, and a line below it. This replaces the gray tags of
  [0026](0026-the-look-of-the-graph.md).

### Sidebar
- The frame of the open project has square corners, and the name of a project has no mark. The name has the same
  look when the project is open or closed. This replaces the mark of [0023](0023-one-frame-for-the-open-project.md).
- The word is "fetch", as the other words of the rows.

## Other options
- Black on white, and white on black: too much contrast for the user.
- The setting `contrast` of the XDG portal: the user chooses the contrast in the app.

## Consequences
- A new gray goes in the four palettes of `theme.rs`.
- A fixed color goes through `theme::readable` or `theme::contrasted`: they know the four themes.
