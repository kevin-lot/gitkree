# 0030. Pattern of the worktree folder
- Date: 2026-12-23
- Status: accepted

## Context
The option was a folder, and the app added `/<project>/<name>` to it. The user did not see this in the field, and
could not have a folder such as `../.worktrees/<project>-<branch>`. The dialogs had their buttons on the left, and the
panels had backgrounds and buttons of different heights.

## Decision

### Pattern
- The option is the full path, with `{project}` and `{branch}`. It replaces the folder of
  [0017](0017-act-on-a-branch-with-a-drag.md).
- The pattern by default is `../.worktrees/{project}/{branch}`: the same place as before. A path that is not full
  starts in the folder of the project, and `~/` is the home folder.
- `{branch}` is necessary: without it, all the worktrees have the same folder. An unknown name is refused.
- The dialog shows the folder of a real branch of the open project during the typing.

### Look of the panels and of the dialogs
- The buttons of a dialog are on the right, and the main one is the last. It is blue, except when it deletes something.
- An icon button has no background. Only a mode that is on has one.
- The description of a commit has no background: a line on its left separates it from the title.

## Other options
- Keep the folder, with a longer explanation: `<project>-<branch>` stays impossible.
- More names, such as `{date}` or `{user}`: no need for them now.
- Change an old saved folder to a pattern: the user writes it again one time.

## Consequences
- `worktree_pattern.rs` is the only place that reads a pattern.
- A saved text that is not a correct pattern is not used: the new worktrees go in the place by default, and the options
  show the error.
- A new dialog uses `theme::end_buttons` and `theme::main_button`.
