# 0020. Delete a branch of origin
- Date: 2026-12-22
- Status: accepted

## Context
After the merge of a pull request, its branch stays on `origin`, and the sidebar shows it. The app deletes
only the local branches ([0013](0013-delete-a-branch.md)): it could not push then. It can push now
([0019](0019-push-a-branch.md)).

## Decision

### The place
A branch of `origin` that the user drags has the zone "Delete on origin" over the graph, in the place of
"Delete branch" ([0017](0017-act-on-a-branch-with-a-drag.md)). A worktree that has the local branch does not
stop it: the local branch stays.

### The confirmation
- The branch goes away for the whole team: the user types its name, then clicks. Enter does not delete.
- The dialog gives the number of the commits that no other branch of `origin` has, and the local branch that
  keeps them, if there is one.
- The dialog fetches `origin` first: a branch that is gone on the server does not keep the commits.

### The deletion
- The command is `git push --quiet --force-with-lease=<branch>:<commit> origin :refs/heads/<branch>`, with
  the hook `pre-push` and the SSH config of the user.
- The commit is the one of the dialog. The server refuses the deletion when a person pushed since this
  fetch.
- The default branch of `origin`, `main` and `master` are never deleted.
- One fetch, push or deletion on `origin` at a time for each project.

## Other options
- Delete the local branch and the one of `origin` together: a mistake loses the two copies.
- A click without the name, as for a local branch: a drop on the wrong zone is then too near to a loss for
  the team.
- `git push origin --delete` without a lease: it deletes the commits that a colleague pushed after the last
  fetch.

## Consequences
- The app can remove a branch of the server. The notification gives the command that brings it back.
- This command needs the commits: git removes them from the computer some weeks later when no branch has them.
- This replaces "A remote branch is not deleted" of 0013.
