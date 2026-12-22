# 0024. Show the last git command
- Date: 2026-12-22
- Status: accepted

## Context
The user wants to see the `git` command of each action, and to copy it. But gitkree runs the `git` program for the
fetch, the push and the commit only ([0014](0014-run-git-for-the-network.md)). libgit2 does the other actions,
without a command.

## Decision
- The [footer](../feature/footer.md) shows the last command of the active project.
- `git_program` records each command that it runs. The UI shows this record, and not a second text that could be
  different.
- For an action of libgit2, `git_command` builds the equivalent command. The tooltip tells that gitkree did it with
  libgit2.
- A command that ran also shows when it failed. An equivalent shows only when the action is done.
- The command never has the password of a URL. A shell reads each word as it is: the special characters are between
  quotes.

## Other options
- The command in the notification: it goes away after some seconds.
- Only the commands that ran: a switch or a rebase would show nothing.
- Run `git` for all the actions: it replaces the checks of gitkree, and it is a different project.

## Consequences
- A new action of libgit2 adds its equivalent in `git_command.rs`, with a test.
- An equivalent is not a proof: gitkree makes its own checks before, and `git` can refuse or do more. For example, a
  cherry-pick on a branch that no worktree has needs a `git switch` first.
- The environment of the command, such as `GIT_SSH_COMMAND`, does not show.
