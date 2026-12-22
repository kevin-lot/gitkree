# Push a branch
- Date: 2026-12-22
- Status: accepted

## Context
`↑ 2` tells that the branch has commits that its upstream does not have. The user wants to send them without
a terminal, also after a rebase.

## Feature
`↑ 2`, on the row of a local branch, is a button. Under the pointer, a word tells what it does. The decisions
are [0019](../decision/0019-push-a-branch.md) and [0022](../decision/0022-act-on-each-remote.md).

| Case | Word | Result of a click |
|---|---|---|
| Only commits to push, `↑ 2` | `push` | The push. |
| Commits to pull too, `↑ 2 ↓ 5` | `pull first` | The [pull](branch-pull.md), with its rebase to confirm. |
| Pushed commits that a rebase wrote again | `force push…` | A dialog gives the commits that the remote loses and gets. |

- The push goes to the remote of the upstream, such as `origin` or `fork`.
- The main branch never shows `force push…`.
- The spinner of [Fetch](remote-fetch.md) shows during the push. A click then does nothing.
- The hook `pre-push` runs in the worktree of the branch, or in the main worktree when none has it.
- A notification gives the number of the pushed commits, or the error of git, of a hook or of the server.
- When the server has commits that the app does not know, the push is refused and nothing changes.
- A branch whose upstream has a different name, or is a local branch, is refused.

## Examples
Good: the user rebases `feat/login`, which is already pushed. The row shows `↑ 3 ↓ 1`, and the button is
`force push…`.

Bad: a colleague pushed a commit on `feat/cart`, and the button is `force push…`: the push would lose this
commit. The button must be `pull first`.
