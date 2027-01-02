# Theme of the system
- Status: applied

The choice Auto of the [theme](../feature/window.md#theme) follows the system. On Linux, winit does not give
the theme, so the app reads it itself (`system_theme.rs`). On the other systems, egui knows it.

- The app reads the setting `color-scheme` of the XDG portal, on D-Bus. Not the command `gsettings`: it is
  only for GNOME, and a process for each read does not see the changes.
- A thread asks for the changes before it reads the value: no change is lost between the two.
- The value 1 is dark. The others are light: GNOME gives 0, no preference, for its light style.
- At the start, the app waits 200 ms at most for the value, only with Auto: the first frame then has the right
  colors.
- Without a portal, the app writes one line on the terminal, and Auto is dark.
- The thread calls the method `Read` of the portal. Not `ReadOne`, which the portal of Debian 12 does not
  have.

## zbus and the screen readers

The library is `zbus`, in one version only. Not `dark-light`: one more dependency for one call.

- The app turns off the feature `accesskit` of eframe, which gives the window to the screen readers: it needs
  an old `zbus` that has an advisory (RUSTSEC-2026-0724). So a screen reader, such as Orca, cannot read the
  window.
- `Cargo.toml` names each feature of eframe. An update of eframe can add a default feature: look at its list.
