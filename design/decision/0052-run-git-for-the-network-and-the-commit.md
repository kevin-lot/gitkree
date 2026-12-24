# 0052. Run the git program for the network and the commit
- Date: 2026-12-24
- Status: accepted

## Context
libgit2 has no SSH and no HTTPS here. It does not read `~/.ssh/config`, does not run the hooks, and does not sign.
So the app could not fetch, push or commit ([0001](0001-rust-egui-libgit2.md)).

## Decision
- The `git` program runs for the fetch, the push and the commit only. A push also sends a tag and deletes a branch of a
  remote. `git2` does all the rest.
- `git_program.rs` runs all the commands, each one in a thread of its own: a hook or a network can take minutes.
- **No question in a terminal.** The app has none, so git and ssh must fail and not ask: `GIT_TERMINAL_PROMPT=0`, an
  empty `GIT_ASKPASS`, `BatchMode=yes` after the SSH command of the user, and time limits for a dead connection. For
  the signature, `SSH_ASKPASS_REQUIRE=force` and no `GPG_TTY`: only a window can ask.
- The errors of git go to a temporary file, not to a pipe: an SSH connection that stays open (`ControlPersist`) keeps
  the pipe open, and the fetch would not end.
- A mirror, which writes in `refs/heads`, is not fetched: the prune would delete the local branches. A remote that
  writes in an other place than `refs/remotes` is fetched without `--prune`.
- The footer shows the last command. For an action of libgit2, `git_command.rs` builds the equivalent one.

## Other options
- `git2` with its feature `ssh`: it ignores `~/.ssh/config`, and the app must check the hosts.
- gitoxide (`gix`): it cannot push and has no hooks.
- `git` for all the actions: the app must parse its messages, and a rebase stops in the middle.

## Consequences
- New code does not run `git` for an other action without a new decision.
- No text shows the password of a URL.
- A new action of libgit2 adds its equivalent in `git_command.rs`, with a test. An equivalent is not a proof: gitkree
  makes its own checks before.
- A key with a passphrase needs an agent. A new host needs one connection in a terminal first.
