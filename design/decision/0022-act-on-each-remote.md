# 0022. Act on each remote
- Date: 2026-12-22
- Status: accepted

## Context
The fetch, the pull, the push and the deletion of a remote branch used only `origin`
([0014](0014-run-git-for-the-network.md), [0018](0018-pull-a-branch.md), [0019](0019-push-a-branch.md),
[0020](0020-delete-a-branch-of-origin.md)). The sidebar shows a card for each remote, and a branch can have its
upstream on a remote such as `fork`: its pull and its push were refused.

## Decision
- **Fetch**: the button fetches each remote, one after the other, as `git fetch --all --prune`. A remote that
  fails does not stop the others: the notification names it, with the error of git. A remote with
  `remote.<name>.skipFetchAll` is not fetched.
- **Pull**: it fetches the remote of the upstream only, then moves the branch forward or plans the rebase.
- **Push** and **force push**: they go to the remote of the upstream.
- **Delete**: a branch of each remote can be deleted. The button is "Delete branch" for all the branches. The
  dialog gives the remote, and the commits that no other branch of this remote has.
- The other rules of 0014, 0018, 0019 and 0020 stay, for each remote.

### The main branch
The default branch of any remote is a main branch, on all the remotes. Git knows the default branch of `origin`
after a clone, but not the one of a remote that the user adds later. So the main branch of `fork` is protected
too.

## Other options
- One `git fetch --all`: the checks of 0014 (a mirror, the prune of the tags) are for one remote.
- `branch.<name>.pushRemote` and `remote.pushDefault`: the arrows compare the branch with its upstream, so the
  push goes there.
- "Delete on fork" on the button: a long name of a remote does not fit.

## Consequences
- New code never writes the name `origin` for the network: it takes the remote of the branch.
- With many remotes, the fetch takes the sum of their times.
