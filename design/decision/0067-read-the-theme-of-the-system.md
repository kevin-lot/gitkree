# 0067. Read the theme of the system
- Date: 2026-12-27
- Status: accepted

## Context
egui follows the theme of the system when winit gives it. On Linux, winit gives none, on Wayland and on X11, so
egui takes the dark theme. The choice Auto of the [theme](../feature/window.md#theme) would do nothing.

## Decision
On Linux, the app reads the setting `color-scheme` of the XDG portal (`org.freedesktop.portal.Settings`), on D-Bus.

- A thread reads the value, then waits for its changes (`system_theme.rs`). The app gives the value to egui, as
  winit does on the other systems.
- The thread asks for the changes before it reads the value: no change is lost between the two.
- The value 1 is dark. The values 0 and 2 are light: GNOME gives 0, no preference, for its light style.
- At the start, the app waits 200 ms at most for the value, only with Auto. So the first frame has the right colors.
- Without a portal, the app writes one line on the terminal, and Auto is dark.

The library is `zbus`, in one version only. The app turns off the feature `accesskit` of eframe, which reads the
window for the screen readers: it needs `zbus` 5, which has an advisory (RUSTSEC-2026-0724).

## Other options
- The `gsettings` command: it is only for GNOME, and a process for each read does not see the changes.
- Accept the advisory and keep `zbus` 5: the defect stays in the app.
- The crate `dark-light`: one more dependency for one call.
- The method `ReadOne` of the portal: it replaces `Read`, but the portal of Debian 12 does not have it.

## Consequences
- The binary for Linux depends on `zbus` directly.
- A screen reader, such as Orca, cannot read the window.
- `Cargo.toml` names each feature of eframe. An update of eframe can add a default feature: look at its list.
- A color that the app draws must be readable in the two modes. New code takes it from the visuals of egui or from
  `theme.rs`: `theme::readable` makes a fixed color darker in the light mode.
