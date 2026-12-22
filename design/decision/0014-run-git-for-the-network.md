# 0014. Run the git program for the network and for the commit
- Date: 2026-12-22
- Status: accepted

## Context
The app runs no `git` process ([0001](0001-rust-egui-libgit2.md)): `git2` reads and writes the
repositories. It has no SSH and no HTTPS, so the user must fetch and push in a terminal. The user
also wants to commit in the app.

libgit2 reads the git config, but not all that git uses:

- With the feature `ssh` of `git2`, it does not read `~/.ssh/config`.
- It does not run the hooks, and does not sign the commits.

## Decision

### The scope
- The app runs the `git` program for three actions only: fetch, push and commit. `git2` stays for all
  the others.
- The fetch is the first one. Push and commit get their own decision for their rules.

### The fetch
- The command is `git fetch --prune --quiet origin`, in the main worktree. It deletes the branches
  `origin/*` that the server does not have any more. The local branches and the files stay.
- An `origin` that writes in `refs/heads` is refused: it is a mirror, and the prune would delete the
  local branches.
- An `origin` that writes in an other place than `refs/remotes`, such as `refs/tags`, is fetched without
  `--prune`: git would delete the local tags.
- The fetch runs in a thread of its own. The worker and the UI do not wait for it.

### No question
The app has no terminal, so git and ssh must fail and not ask:

- `GIT_TERMINAL_PROMPT=0` and an empty `GIT_ASKPASS` for git.
- `BatchMode=yes` for ssh. The option goes after the SSH command of the user (`GIT_SSH_COMMAND` or
  `core.sshCommand`), which stays in use. `git config` reads it: libgit2 does not know the condition
  `hasconfig` of `includeIf`.
- A dead connection ends: `ConnectTimeout` and `ServerAliveInterval` for ssh, `http.lowSpeedTime`
  for HTTPS.

The errors of git go to a temporary file, not to a pipe: an SSH connection that stays open
(`ControlPersist`) would keep the pipe open, and the fetch would not end. The app shows the
`fatal:` line and the two lines before it, without the passwords of the URLs.

## Other options
- `git2` with its feature `ssh`: it ignores `~/.ssh/config`, and the app must do the authentication
  and the check of the hosts.
- `git2` with a transport of the app that runs `ssh`: it needs `unsafe` code, which the project
  forbids, and it does not give HTTPS, the hooks or the signature.
- gitoxide (`gix`): it is all in Rust and its fetch works, but it cannot push and has no hooks. We use
  it when it can do all that the app needs.
- `git` for the network, and `git2` for the commit: the hooks and the signature are lost.

## Consequences
- The fetch needs `git` on the computer. Without it, the app tells it, and the rest works.
- A key with a passphrase needs an agent. A new host needs one connection in a terminal first.
- New code must not run `git` for an other action without a new decision.
