# 0032. Save the widths of the panels
- Date: 2026-12-23
- Status: accepted

## Context
egui saves the size of a panel, but its key contains the `TypeId` of Rust. Another version of Rust or of egui changes this
id: after such an update of the app, the panels had their first width again. The sidebar also kept the width that a long
name gave to it.

## Decision
- The app saves the widths that the user chose, with its other data: `sidebar_w` and `details_w` in `Persisted`.
- `side_panel.rs` shows the two panels. It writes the width in the state of egui before each frame, and reads it after
  a drag of the border.
- Only a drag changes the saved width. A long name makes the sidebar wider, and a small window makes a panel narrower,
  only for the time that they need it.

## Other options
- The memory of egui alone: it is lost with some updates.
- `Panel::exact_size`: the user cannot drag the border.

## Consequences
- The id of the border (`__resize`) is not in the public API of egui. A test drags the border, and it fails if a new
  version of egui changes the id.
