# 0004. Write the settings of the branches and of origin
- Date: 2026-12-19
- Status: accepted

## Context
The switch of the main worktree was the only write of the app ([0003](0003-switch-the-main-worktree.md)).
The user had to open a terminal to rename a branch, to set its upstream, or to set the URL of
`origin`.

## Decision

### The writes
The app writes three settings, after a dialog that the user validates:

| Setting | As |
|---|---|
| The name of a local branch | `git branch -m` |
| The upstream of a local branch | `git branch --set-upstream-to` and `--unset-upstream` |
| The URL of `origin` | `git remote set-url`, or `git remote add` when `origin` does not exist |

### The place
`gitkree-core/src/settings.rs` does them with `git2`, without a `git` process. The worker runs it,
then loads the project again. The snapshot has the values that the dialog shows: the UI reads no
config.

### A missing upstream
The upstream can be a remote branch that does not exist yet, if its remote exists. git has the same
state after `git push -u` and the deletion of the remote branch. libgit2 refuses it, so the app then
writes `branch.<name>.remote` and `branch.<name>.merge` in the config of the repository.

### The refusals
- The new name is not valid, or a branch has it.
- A rebase or a bisect of the branch is in progress: git writes the old name when it ends.
- No remote has the name that the upstream starts with.
- The URL is empty, starts with `-`, or has a control character.

## Other options
- Run `git`: it needs git on the system, and the app must parse its messages.
- Refuse a missing upstream, as libgit2 does: a new branch could not get its upstream before its
  first push.
- Test the URL: it needs the network, and the app has no https and no ssh.

## Consequences
- This decision adds to 0003: the app writes through `checkout::switch` and `settings::apply` only.
  A new write needs a new decision.
- A rename does not change the remote branch.
- After a new URL, the branches `origin/*` stay the old ones until the next `git fetch`.
- No notification and no log shows the URL: it can have a password.
