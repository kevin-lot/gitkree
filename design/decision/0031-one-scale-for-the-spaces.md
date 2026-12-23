# 0031. One scale for the spaces
- Date: 2026-12-23
- Status: accepted

## Context
Each file had its own spaces: 2, 4, 6, 8, 10, 12, 16 and 20 px. The details of a commit were compressed: 11 px around
a separator, and lines of 20 px. Two parts of the window were not aligned.

## Decision

### Spaces
Four spaces in `theme.rs`, and no other one:

| Name | Size | Use |
|---|---|---|
| `TINY` | 4 px | Between two things that go together, such as two tool buttons. |
| `SMALL` | 8 px | Inside a block: between two widgets, or between a title and its list. |
| `MEDIUM` | 16 px | Between two blocks: above and below a separator, below a title, around a panel. |
| `LARGE` | 24 px | Around the content of a dialog. |

### Heights and corners
| Name | Size | Use |
|---|---|---|
| `ROW_H` | 28 px | A row, a button, a field. |
| `TITLE_H` | 32 px | The title of a project. |
| `RADIUS` | 8 px | The corners of a button, of a field and of a row. |
| `RADIUS_DIALOG` | 12 px | The corners of a dialog, of a menu and of a notification. |

### Helpers
- `theme::separator` draws a line with 16 px above and below it.
- `theme::title` draws a title with 16 px below it.
- `theme::end_buttons` puts 16 px above the buttons of a dialog.

### What keeps its own sizes
The rows and the labels of the graph, and the lines of a diff: they show as many commits and as much code as before.

## Other options
- 12 px in the scale: one more choice, with no clear use. 16 px does the same work.
- Larger rows in the graph: fewer commits on the screen.

## Consequences
- New code takes its spaces from `theme.rs`: no number in `add_space`, in a margin or in a corner.
- The details of a commit are higher. A long list of files scrolls earlier.
