# Branch upstream
- Date: 2026-12-19
- Status: accepted

## Context
`git pull` and `git push` use the upstream of a branch. A new local branch has none, and a terminal
was necessary to set it.

## Feature
A local branch of the sidebar dropped on the button "set upstream" opens a dialog with the upstream of the branch: see [0004](../decision/0004-write-the-settings-of-the-branches.md).

- Without an upstream, the field starts with `origin/<branch>`.
- A list gives the remote branches, the one with the same name first. A click puts its name in the
  field.
- The remote branch can be missing: the first `git push` creates it. Its remote must exist.
- An empty field removes the upstream.
- A [notification](notifications.md) gives the result.

## Examples
Good: the user creates `feat/x`, sets `origin/feat/x`, then runs `git push`.

Bad: the app refuses `origin/feat/x` because nobody pushed it yet.
