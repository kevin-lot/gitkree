# 0039. A sidebar without margins
- Date: 2026-12-23
- Status: accepted

## Context
The open project was a card with a frame, and 16 of empty space on each side. The sidebar took much of the window.
"Add repository…" and the gear were at the bottom, far from the projects.

## Decision
- The projects touch the two sides of the sidebar. The open project has no frame: lines divide its sections, and its
  title keeps its blue background.
- The first width goes from 380 to 348, and the lowest one from 320 to 288. The names keep the same space.
- "Add repository…" and the gear are at the top. `theme::HEADER_H` gives the height of this line and of the titles of
  the graph: their lines are aligned.

This replaces the frame of the open project and the bottom of the sidebar of [0021](0021-the-look-of-the-app.md).

## Other options
- A margin of 8 with the frame: it gives only half of the space.

## Consequences
- A text of the sidebar starts at 16 from the side, as the text of "Add repository…".
- The scroll bar keeps a space of 4 before the border: the border would take the pointer in its place.
- A width that the user chose stays: the names get the space.
