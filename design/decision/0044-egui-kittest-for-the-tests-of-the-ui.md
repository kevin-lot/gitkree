# 0044. egui_kittest for the tests of the UI
- Date: 2026-12-24
- Status: accepted

## Context
The tests of the UI made their frames by hand: the input of egui, the key events, the search of a text in the shapes.
Each file had its own copy, and a test could forget a frame that the real window has.

## Decision
- The tests use `egui_kittest`, from the authors of egui. It is a dev-dependency: it is not in the app.
- `screen.rs` adds what the library does not have: the theme of the app, a window without a margin, the answers of the
  frames, and the texts that the app paints itself (the accessibility tree does not have them).
- `touchpad.rs` and `system_theme.rs` keep their own input: they test the raw events, not a window. One test of
  `theme.rs` also keeps its frame.

## Other options
- A type of our own for all of it: it does again what the library does, and it changes with each version of egui.

## Consequences
- A field needs a name for the accessibility tree: `labelled_by` the label next to it, or `accessible_name`. The
  library stops a test without it.
- Two widgets with the same id stop a test. It found one: a file in "Not staged" and in "Staged".
- `egui_kittest` has the version of egui: change them together.
