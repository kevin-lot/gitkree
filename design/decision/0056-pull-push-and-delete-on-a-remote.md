# 0056. Pull, push and delete on a remote
- Date: 2026-12-24
- Status: accepted

## Context
A push can replace the commits of a colleague, and a deletion goes away for the whole team. The app must know what the
server has before it writes there.

## Decision
- **The remote is the one of the upstream**, never the name `origin` in the code. The fetch goes to all the remotes, one
  after the other.
- **A pull fetches first**, then `git2` moves the branch. A branch with commits of its own gets the dialog of the
  rebase.
- **A push goes only to the branch with the same name**, as the mode `simple` of git: a branch made from `origin/main`
  can have it as its upstream.
- **A force push is possible only when the reflog of the branch has the last commit of its upstream.** If not, the
  commits are from a different person or computer: pull first.
- **A force push and a deletion give the commit that the user saw**: `--force-with-lease=<branch>:<commit>`. The server
  refuses when its branch moved.
- **The main branch never gets a force push or a deletion**: the default branch of any remote, `main` and `master`.
- The user types the name of the branch to delete it.
- One fetch, push or deletion at a time for each project.

## Other options
- `git pull`: it works only on the branch of a worktree, and can stop with a conflict halfway.
- `--force-with-lease` without a commit: a fetch in the background makes it accept the unknown commits.
- `--force-if-includes`: it does the check of the reflog only when git runs, not before the click.
- `branch.<name>.pushRemote`: the arrows compare the branch with its upstream, so the push goes there.
- Delete the local branch and the remote one together: a mistake loses the two copies.

## Consequences
- A clone has no reflog of the work done on a different computer: there, the app asks to pull first.
- The notification of a deletion gives the command that brings the branch back. git removes the commits some weeks later
  when no branch has them.
