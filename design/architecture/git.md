# libgit2 and the git program
- Status: applied

`git2` reads the repositories and does all the work that it can. The `git` program runs only for what libgit2
does not do. libgit2 has no HTTPS and no SSH here, runs no hook, does not sign, and runs no filter.

| `git` runs for | Why |
|---|---|
| A fetch, a push, and the numbers of the pull requests | The network, with the SSH config of the user. |
| A commit and an amend | The hooks and the signature. |
| [A commit that is written again](new-commits.md), only when the user signs | The signature. |
| [A conflict that the user resolves](conflicts.md) | The state is the one of a terminal, in `.git`. |
| [The creation and the apply of a stash](stash.md) | libgit2 cannot stash the staged files alone. |

- A new use of `git` needs a draft in this folder first, and the yes of the user.
- Not `git` for all: it is slow to parse on a long history, and a rebase stops in the middle.
- Not the feature `ssh` of `git2`: it ignores `~/.ssh/config`, and the app must check the hosts.
- Not gitoxide (`gix`): it cannot push and has no hooks.

## No question in a terminal

The app has no terminal, so git and ssh must fail and not ask. New code starts from `network_command`,
`signing_command` or `command` of `git_program.rs`, which set this.

- For the network, the options that stop the questions come after the SSH command of the user, and a dead
  connection has a time limit.
- For a signature, only a window can ask for a passphrase.
- So a key with a passphrase needs an agent, and a new host needs one connection in a terminal first.

The output of git goes to a temporary file, not to a pipe: an SSH connection that stays open
(`ControlPersist`) keeps the pipe open, and the command would not end.

## The command that the user sees

The [footer](../feature/window.md#footer) shows the last command. For an action of libgit2, `git_command.rs`
builds the command that does the same.

- A new action of libgit2 adds its equivalent there, with a test. Build it before the action: the action
  changes what it reads.
- The equivalent is not a check: gitkree makes its own checks first.
- No text shows the password of a URL.
