# 0038. One place for the buttons
- Date: 2026-12-23
- Status: accepted

## Context
`theme.rs` has the colors and the spaces ([0031](0031-one-scale-for-the-spaces.md)), but each part of the app made its
own buttons: `app.rs` had two kinds, `drop_zones.rs` had its own sizes, and the dialogs used the ones of egui. The texts
had different sizes.

## Decision
`button.rs` has all the kinds. Each one is 28 high. A text has the size 12, with 16 on each side.

| Kind | Look | Example |
|---|---|---|
| `main` | The background of a selection. | "Save" |
| `normal` | A gray background. | "Cancel" |
| `quiet` | A background under the pointer only. | "Add repository…" |
| `icon` | An icon alone, 32 wide. A background under the pointer, or when it is on. | The gear |
| `drop` | The color of its action. It accepts a dragged thing. | "new branch" |

## Other options
- Change the style of the buttons of egui: the menus, the lists and the names of the projects would also change.

## Consequences
- A new button comes from `button.rs`, not from `egui::Button`.
- The exceptions are not buttons for the user: the name of a project, the words of a menu, the small icon at the end of
  the row of a file, and the names of the pattern in the options.
