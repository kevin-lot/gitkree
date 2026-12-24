# 0046. One type for the data that loads
- Date: 2026-12-24
- Status: accepted

## Context
The UI waits for the data of the worker: a project, the files of a commit, a diff, the plan of a dialog. Each one loads,
has an error, or is ready. Three enums and one option had these cases.

The app also had the same `match` in 13 places to get the snapshot of a project. In each frame, it took the snapshot
of the open project out of the list, because a panel changes the app while it reads the snapshot. A return before the
end of the frame lost the project.

## Decision
- `loaded.rs` has `Loaded`: `Loading`, `Error` or `Ready`. `show` draws a spinner, the error, or the data. `show_with`
  has an other drawing for the load.
- `projects.rs` has `Projects`: the list of the projects. `snapshot` gives the snapshot of a project that is ready.
- The snapshot is in an `Rc`. A panel has its own reference during its frame, and the project stays in the list.
- `Planned`, of [0045](0045-one-window-for-the-dialogs.md), has a `Loaded`.

## Other options
- Take the snapshot out of the list, and put it back at the end of the frame: each new return can lose the project.
- A copy of the snapshot in each frame: it has all the commits, and the copy is slow.
- `Arc`: only the thread of the UI has the snapshot after the worker gives it.

## Consequences
- The UI does not change a snapshot: the worker sends a new one.
- New data from the worker is a `Loaded`, not an enum of its own.
- The sidebar and the center draw the load and the error of a project themselves: the sidebar has "Retry", and the center
  puts them in its middle.
