# Architecture

How gitkree is built, and the rules for new code.

## Crates

| Crate | Function |
|---|---|
| `crates/gitkree-core` | The model: reads the repositories, calculates the graph, and switches the main worktree. No UI. New git work goes here. |
| `crates/gitkree-exit` | The names of the early exits: `or_error()` on a `Result` and `or_none()` on an `Option`, before each `?`. The other crates use it. |
| `crates/gitkree` | The app: the UI, the worker thread and the command line. |

## Modules

| File | Function |
|---|---|
| `gitkree/src/main.rs` | Reads the arguments (`--dump`, `--version`, paths) and starts eframe. |
| `gitkree-core/src/git.rs` | Loads a repository with `git2`: worktrees, refs, the items of the sidebar, revwalk, and the reach masks. |
| `gitkree-core/src/names.rs` | The types of the names of git: a branch, a remote and its URL, a tag, a full name, an upstream, a worktree. |
| `gitkree-core/src/checkout.rs` | Switches the main worktree to a branch. |
| `gitkree-core/src/delete_remote_branch.rs` | Deletes a branch of a remote: the plan, then the push. |
| `gitkree-core/src/pull.rs` | Fetches, then moves a branch forward to its upstream, or gives the plan of its rebase. |
| `gitkree-core/src/push.rs` | Pushes a branch to its upstream: the normal push, and the force push with its plan. |
| `gitkree-core/src/branch_move.rs` | Moves a branch to a commit, with the files of its worktree or without them: the lock, the check, the reflog. |
| `gitkree-core/src/rebase.rs` | Rebases a branch: the plan, then the new commits in memory. |
| `gitkree/src/message_edit.rs` | Changes the message of a commit in the details. |
| `gitkree/src/message_field.rs` | The text field of a message: in the commit form, in the details, and in the dialog of a squash or of a revert. |
| `gitkree-core/src/rewrite.rs` | Changes the commits of a branch: move, squash, message, revert. |
| `gitkree-core/src/squash.rs` | Finds the commits that a [squash merge](decision/0033-skip-the-commits-of-a-squash-merge.md) already has. |
| `gitkree-core/src/settings.rs` | Reads and writes the name and the upstream of a branch, and the URL of `origin`. |
| `gitkree-core/src/tag.rs` | Creates a tag, and pushes it. |
| `gitkree-core/src/undo.rs` | Puts a branch back where it was before an action. |
| `gitkree-core/src/changes.rs` | Gives the files that a commit changes, and the files of a worktree that are not committed. |
| `gitkree-core/src/people.rs` | Gives the author, the committer and the co-authors of a commit. |
| `gitkree-core/src/colors.rs` | Gives each branch the number of its color. |
| `gitkree-core/src/paths.rs` | The types of the paths: a project, a worktree, a git folder, a file of a repository. |
| `gitkree-core/src/positions.rs` | The types of the positions in the lists of a snapshot. |
| `gitkree-core/src/file_diff.rs` | Gives the diff of one file, committed or not. |
| `gitkree-core/src/git_command.rs` | The `git` commands that the footer shows: the ones that ran, and the equivalent of what libgit2 does. |
| `gitkree-core/src/graph.rs` | Calculates the lanes, one time for each load. A change to the lanes comes with a test in this file. |
| `gitkree/src/dump.rs` | Writes the model as a text, for `--dump`. |
| `gitkree/src/button.rs` | The [buttons](decision/0038-one-place-for-the-buttons.md) of the app: one height, one size of text. |
| `gitkree-core/src/moved_lines.rs` | Finds the lines of a diff that only change their place. |
| `gitkree/src/folder_picker.rs` | The dialog "Add repository…". |
| `gitkree/src/console.rs` | The only place that writes on the terminal. |
| `gitkree/src/worker.rs` | Background thread: loads, `notify` watcher, debounce. Uses channels. |
| `gitkree/src/diff_view.rs` | Draws the lines of a diff. |
| `gitkree/src/graph_view.rs` | Draws the rows: branch labels, graph, text, tag labels. |
| `gitkree/src/system_theme.rs` | Reads the theme of the system on Linux, in a thread. |
| `gitkree/src/theme.rs` | The fonts, the colors and the [spaces](decision/0031-one-scale-for-the-spaces.md) of the app. |
| `gitkree/src/time_marks.rs` | Finds the rows that get a time mark, and its text. |
| `gitkree/src/touchpad.rs` | Corrects the scroll of a touchpad on Wayland, and continues it. |
| `gitkree/src/action.rs` | The [actions](decision/0047-one-type-for-the-actions-on-a-project.md) of the user on a project, from all the panels. |
| `gitkree/src/app.rs` | State, panels, persistence. |
| `gitkree/src/commit_menu.rs` | The selection of several commits, and the menu of the graph. |
| `gitkree/src/delete_remote_branch_dialog.rs` | The confirmation of the deletion of a branch of a remote: its name. |
| `gitkree/src/dialog.rs` | The dialog that is open. |
| `gitkree/src/drag.rs` | The drag of a branch, of commits, of `origin` or of a worktree: what a drop does in each place of the sidebar. |
| `gitkree/src/drop_zones.rs` | The buttons of a drag: over the graph for a commit, under the sidebar for the others. |
| `gitkree/src/loaded.rs` | The [data that loads](decision/0046-one-type-for-the-data-that-loads.md): it loads, it has an error, or it is ready. |
| `gitkree/src/name_field.rs` | The text field of a dialog, and its focus. |
| `gitkree/src/options_dialog.rs` | The options of the app, and their dialog. |
| `gitkree/src/planned.rs` | What a dialog waits for before the user can confirm: it waits, it is refused, or it is ready. |
| `gitkree/src/project_order.rs` | The drag of a project to another place of the sidebar. |
| `gitkree/src/projects.rs` | The list of the projects, and their snapshots. |
| `gitkree/src/push_dialog.rs` | The confirmation of a force push. |
| `gitkree/src/rebase_dialog.rs` | The dialog of a rebase: the plan, the confirmation. |
| `gitkree/src/report.rs` | What an action did: its text, success or error, and its undo. One function for each action. |
| `gitkree/src/reset_dialog.rs` | The confirmation of a soft reset. |
| `gitkree/src/rewrite_dialog.rs` | The message of a changed commit, or the confirmation of a move. |
| `gitkree/src/screen.rs` | Only for the tests: a window without a screen, with [egui_kittest](decision/0044-egui-kittest-for-the-tests-of-the-ui.md). |
| `gitkree/src/settings_dialog.rs` | The dialog of a setting. |
| `gitkree/src/tag_dialog.rs` | The dialog of a new tag. |
| `gitkree/src/window.rs` | The [window](decision/0045-one-window-for-the-dialogs.md) of all the dialogs: title, buttons, Enter, Esc, and the answer to the app. |
| `gitkree/src/worktree_dialog.rs` | The dialog of a new worktree: its name, or the name of its new branch. |
| `gitkree/src/worktree_pattern.rs` | Checks the pattern of the options, and gives the folder of a new worktree from it. |
| `gitkree/src/side_panel.rs` | The panels on the two sides, with the [widths](decision/0032-save-the-widths-of-the-panels.md) that the user chose. |
| `gitkree/src/sidebar.rs` | The items of a project in the sidebar: the worktree slots, the branches, the remote branches. |
| `gitkree/src/notifications.rs` | The queue of the notifications, their time, and their card. |
| `gitkree/src/icons.rs` | The icon of each kind of item. |

## Git access

`git2` reads the repositories directly, without a `git` process. It compiles libgit2
(`vendored-libgit2`) without https and ssh, so the binary needs no OpenSSL and no system libgit2.
The app reads the local repositories, and it writes only to switch the branch of the main worktree
([0003](decision/0003-switch-the-main-worktree.md)), to change the settings of the branches and of
`origin` ([0004](decision/0004-write-the-settings-of-the-branches.md)), and to rebase a branch
([0005](decision/0005-rebase-a-branch-in-memory.md)), to create a branch
([0006](decision/0006-create-a-branch.md)), to reset a branch
([0007](decision/0007-reset-a-branch-soft.md)), to stage and unstage files
([0008](decision/0008-stage-and-unstage.md)), to switch any worktree and create a worktree
([0009](decision/0009-switch-and-add-a-worktree.md)), to remove and prune worktrees
([0010](decision/0010-remove-a-worktree.md)), to cherry-pick a commit
([0012](decision/0012-cherry-pick-a-commit-on-a-slot.md)), to delete a local branch
([0013](decision/0013-delete-a-branch.md)), and to change the commits of a branch and create a tag
([0025](decision/0025-change-the-history-from-the-graph.md)).

Three actions run the `git` program (`git_program.rs`): the fetch of the remotes and the push, which also
sends a tag and deletes a branch of a remote ([0022](decision/0022-act-on-each-remote.md)), for the SSH
config and the credentials of the user ([0014](decision/0014-run-git-for-the-network.md),
[0019](decision/0019-push-a-branch.md)), and the commit, for the hooks and the signature
([0015](decision/0015-commit-the-staged-files.md)).

## Threads

The UI thread never does git I/O. It sends requests to the worker and shows the last snapshot
that it received. All the git work runs on the worker.

The dialog "Add repository…" is a future of `rfd`. The UI polls it at each frame, and its waker
asks for a frame when the user answers: no async runtime is necessary.

The worker reads the files of a commit when the user selects it, and the diff of a file when the user
clicks it, without the wait of a load. It switches the branch when the user double-clicks it, and
writes a setting or rebases a branch when the user validates the dialog. It then loads the project
again.

A fetch, a push or a commit can take minutes: the worker starts a thread for it, and this thread sends the
result to the worker. A pull fetches in such a thread, then the worker moves the branch
([0018](decision/0018-pull-a-branch.md)).

The worker watches the common `.git` folder, with the refs, `HEAD`, the index and `worktrees/`. It
ignores the `.lock` files. When no new event comes for 300 ms, it loads the repository again.

Nothing watches the files of the worktrees. The UI tells the worker which project to follow: the active
one, when the window has the focus. The worker reads its worktrees every 5 seconds
([Uncommitted changes](feature/uncommitted-changes.md#refresh)).

## Errors

The error types use `thiserror`. The error of a `Result` is never a `String` or a `Box<dyn Error>`.

| Type | What it tells |
|---|---|
| `OpenError` (`git.rs`) | Why a repository cannot open. |
| `LoadError` (`git.rs`) | Why a repository cannot load. |
| `FilesError` (`changes.rs`) | Why the changed files cannot be read. |
| `DiffError` (`file_diff.rs`) | Why the diff of a file cannot be read. |
| `SwitchError` (`checkout.rs`) | Why the switch of a branch is refused. |
| `Refusal` (`commit.rs`) | Why there is no commit. |
| `Refusal` (`delete_remote_branch.rs`) | Why a branch of a remote is not deleted. |
| `Refusal` (`fetch.rs`) | Why a fetch fails. |
| `RunError` (`git_program.rs`) | Why the `git` program gives no result. |
| `Refusal` (`pull.rs`) | Why a pull is refused. |
| `Refusal` (`push.rs`) | Why a push is refused. |
| `Refusal` (`rebase.rs`) | Why a rebase is refused. |
| `WriteError` (`settings.rs`) | Why a setting is not written. |
| `SpawnError` (`worker.rs`) | Why the worker thread does not start. |
| `CommandError` (`main.rs`) | Why the program stops with a failure. |

- The message of a variant contains the message of its cause. Show an error with `{error}`, not with
  its chain of sources: the cause would show two times.
- `#[from]` is only for an error type of this project. For the others, write `.map_err(…)`: the
  line tells what failed.
- For a `git2::Error`, the message uses `message()`: its `Display` adds the codes of libgit2.

## Data model

- The revwalk gives the commits in topological order.
- `reach_masks` gives a `u64` for each commit: bit `k` is set when tip `k` can reach the commit.
  One pass in topological order propagates the bits from each tip to the parents.
- The loader gives each local branch its `divergence` to its upstream, with
  `graph_ahead_behind` of libgit2.
- The loader uses it for `wt_mask` (the worktrees that contain a commit, in the details).
- The loader gives each commit its `owner`: the item whose branch is the closest above the commit,
  along the first parents (`owners`). The commits of the main branch have none. See
  [branch colors](feature/branch-colors.md).
- The UI gives each row a mask with the bit of the color of its owner, one time for each load.
- `lane_masks` gives the masks of the lanes at the top of each row, from these masks: a lane keeps
  the mask of its first line. The color of
  a lane comes from it: a lane that crosses a row does not belong to the commit of the row.
- The rows of the graph are the uncommitted changes, then the commits. `graph_row` gives the row of a
  commit. In the layout, each uncommitted row has its own lane, down to the last commit of its worktree.
- The loader gives the layout the tip of the main branch and its first parents (`first_parents`).
  They stay in lane 0: see [main lane](feature/main-lane.md).
- An item of the sidebar has a [key](feature/sidebar-items.md#items) that stays the same between
  two loads.
- The graph view draws only the visible rows (`show_rows`).
- eframe saves the projects, the active project and the sizes, every 30 seconds and when the app
  stops.

## Packages

- Linux: an RPM and a deb, from signed repositories. See [release.md](release.md).
- macOS: `cargo-packager` makes the `.app`, on a Mac. Its configuration is in
  `[package.metadata.packager]` of `crates/gitkree/Cargo.toml`. A release for macOS needs a signed
  and notarized app, or Gatekeeper shows a warning.
- The icon and the menu entry are in [crates/gitkree/icons](../crates/gitkree/icons/README.md).
- wgpu draws the window: Metal on macOS, Vulkan or GL on Linux.
