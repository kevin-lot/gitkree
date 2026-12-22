# Branch divergence
- Date: 2026-12-20
- Status: accepted

## Context
The user works on many projects. To know which branch needs a push or a pull, they had to open a
terminal and run `git status` in each one.

## Feature
A row of the sidebar shows, on its right, the distance of a local branch to its upstream.

| Case | Badge |
|---|---|
| The branch has commits that the upstream does not have | `↑ 2`: 2 commits to push |
| The upstream has commits that the branch does not have | `↓ 5`: 5 commits to pull |
| Both | `↑ 2 ↓ 5` |
| Up to date | No badge |
| No upstream, or the upstream branch is missing | No badge |

- The tooltip gives the counts in words, such as "2 commits to push, 5 commits to pull".
- The counts use the local copy of the remote branch: they change after a
  [fetch](remote-fetch.md).
- The two badges are also buttons: `↑ 2` [pushes](branch-push.md) the branch, and `↓ 5`
  [pulls](branch-pull.md) it.
- The badge has the color of the weak text. A long name stops before it.

## Examples
Good: `feature` has 2 new commits, and `origin/feature` has none of them. The row shows `↑ 2`.

Bad: the remote has a new commit, but the user did not fetch. The row shows no `↓ 1`: the app
does not know the commit yet.
