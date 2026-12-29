# 0071. The tags are the ones of origin
- Date: 2026-12-30
- Status: accepted

## Context
git has `origin/feat/login` for a branch, but no `origin/v1.4` for a tag: all the tags are in one list. With `v1.4` in
the repository, nothing tells if it comes from `origin`, or if the user made it and did not push it.

A fetch adds tags, but does not move or delete them. A tag that was deleted on `origin` stayed in the graph for ever, and
a tag that was deleted only in the repository came back at the next fetch.

## Decision
- **`origin` has the tags. The local tags are a copy.** The app never makes a tag that is only local.
- **A new tag and a deletion write on `origin` first**, then on the copy. When `origin` refuses, nothing changes.
- **Each fetch of `origin` makes the copy again**, with `--prune --prune-tags --force`: the tags that `origin` does not
  have are deleted, and the others are at the commit of `origin`. The fetch does not go into the submodules
  (`--no-recurse-submodules`): git would also delete their local tags.
- **The tags of the other remotes do not come** (`--no-tags`): the next fetch of `origin` would delete them.
- **The app never does a checkout of a tag.** A new branch or a new worktree starts at its commit.
- A deletion gives the commit that the copy had, as for [a branch](0056-pull-push-and-delete-on-a-remote.md): `origin`
  refuses when its tag moved.
- A project without `origin` has only local tags, and no fetch deletes them.

## Other options
- Keep the list of the tags of the last fetch, to know which ones are new and which ones are gone: a second state to keep
  correct, for a tag that is never pushed. The user has none.
- Show the tags that are not on `origin`, with a push for each one: a tag that only one computer has names a version for
  nobody.

## Consequences
- A tag made in a terminal and not pushed goes away at the next fetch of `origin`. This is the only deletion without a
  confirmation ([0064](0064-write-without-a-loss.md)). A commit that only this tag had is lost some weeks later.
- After a change of the URL of `origin`, the fetch replaces all the tags.
- A new tag needs the network.
