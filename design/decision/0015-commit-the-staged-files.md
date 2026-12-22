# 0015. Commit the staged files with the git program
- Date: 2026-12-22
- Status: accepted

## Context
The app stages the files ([0008](0008-stage-and-unstage.md)), but the user must open a terminal to
commit them. The decision [0014](0014-run-git-for-the-network.md) permits the `git` program for the
commit, for its hooks and its signature.

## Decision

### The command
- `git commit --quiet --file=-`, in the folder of the worktree. The message comes from the standard
  input: git does not open an editor.
- Only the index goes in the commit: the files that are not staged stay as they are.
- The hooks run, and git signs when the config of the user asks for it.
- The commit runs in a thread of its own: a hook can take minutes.

### The refusals
The app refuses before it runs git:

- An empty message, or no staged file.
- A worktree without a branch: no branch would keep the commit.
- A merge, a rebase or a different operation in progress: the user finishes it with git.
- A staged submodule: the list "Staged" does not show the submodules, and git commits all the index.

During the commit, the buttons that stage and unstage are off: git reads the index again after the
`pre-commit` hook, and a file staged then goes in the commit.

### No question in a terminal
- `SSH_ASKPASS_REQUIRE=force`: an SSH key with a passphrase asks in a window, or fails. Without it,
  `ssh-keygen` waits for an answer in the terminal that started the app.
- `GPG_TTY` is removed, for the same reason. The agent of GPG can open its window.

### The errors
The form shows all that git and the hooks wrote, and keeps the message for the next try. The
notification shows the last line.

## Other options
- `git2`: it does not run the hooks and does not sign.
- Amend: it writes the history again, and needs its own rules for a commit that is pushed.
- Commit all the files, as `git commit --all`: the list "Staged" already shows what goes in the
  commit, and "Stage all" is one click.
- Permit a commit without a branch, as git does: it is easy to lose.

## Consequences
- The hooks get the `PATH` of the app, not the one of a terminal: a hook can miss a tool.
- The app cannot stop a hook that does not end.
- `git_program.rs` runs all the commands of `git`. New code uses it.
