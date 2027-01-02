# Remotes and tags
- Status: applied

A push can replace the commits of a colleague, and a deletion goes away for the whole team. So the app knows
what the server has before it writes there. [The feature](../feature/remotes.md) tells the cases and the
words.

## Fetch and pull

- A fetch goes to the remotes one after the other, without the ones that the user keeps out of
  `git fetch --all`.
- A mirror, which writes in `refs/heads`, is not fetched: the prune would delete the local branches. A remote
  that writes in another place than `refs/remotes` is fetched without `--prune`.
- A pull fetches first, then `git2` moves the branch. Not `git pull`: it works only on the branch of a
  worktree, and can stop with a conflict halfway.

## Push and deletion

- The remote of a pull and of a push is the one of the upstream, not `origin`.
- A push goes only to the branch with the same name, as the mode `simple` of git: a branch made from
  `origin/main` can have it as its upstream. Not `branch.<name>.pushRemote`: the arrows compare the branch
  with its upstream, so the push goes there.
- A force push is possible only when the reflog of the branch has the last commit of its upstream. If not, the
  commits are from a different person or computer: pull first. A clone has no reflog of the work done on a
  different computer, so the app asks to pull first there.
- A force push and a deletion give the commit that the user saw: `--force-with-lease=<branch>:<commit>`. The
  server refuses when its branch moved. Not without the commit: a fetch in the background makes git accept the
  unknown commits. Not `--force-if-includes`: it checks the reflog only when git runs, not before the click.
- The main branch never gets a force push or a deletion: the default branch of any remote, `main` and
  `master`.
- Not the deletion of the local branch with the remote one: a mistake loses the two copies.
- The notification of a deletion gives the command that brings the branch back. git removes the commits some
  weeks later, when no branch has them.

## Tags

`origin` has the tags, and the local tags are a copy. git has one list for all the tags, so nothing tells if a
local tag is on `origin`. Thus, with an `origin`, the app never makes a tag that is only local.

- A new tag and a deletion write on `origin` first, then on the copy. When `origin` refuses, nothing changes.
  A deletion gives the commit that the copy had, as for a branch.
- Each fetch of `origin` makes the copy again: the tags that `origin` does not have are deleted, and the
  others move to the commit of `origin`. The fetch does not go into the submodules: git would also delete
  their local tags.
- The tags of the other remotes do not come: the next fetch of `origin` would delete them.
- The app never does a checkout of a tag. A new branch or a new worktree starts at its commit.
- A project without `origin` has only local tags, and no fetch deletes them.

So a tag made in a terminal and not pushed goes away at the next fetch of `origin`, without a confirmation. A
commit that only this tag had is lost some weeks later. After a change of the URL of `origin`, the fetch
replaces all the tags.

- Not a list of the tags of the last fetch, to know the new ones: it is a second state to keep correct, for a
  tag that is never pushed.
- Not a push for each tag that is not on `origin`: a tag that only one computer has names a version for
  nobody.
