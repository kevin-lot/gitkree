# Pull a branch
- Date: 2026-12-22
- Status: accepted

## Context
`↓ 5` tells that the upstream has commits that the branch does not have. The user wants them without a
terminal, also for a branch that no worktree has.

## Feature
`↓ 5`, on the row of a local branch, is a button. Under the pointer it becomes `pull ↓ 5`. The decisions are
[0018](../decision/0018-pull-a-branch.md) and [0022](../decision/0022-act-on-each-remote.md).

| Case | Result of a click |
|---|---|
| No commit of its own | A fetch, then the branch and its files move forward. |
| Commits of its own, `↑ 2 ↓ 5` | A fetch, then the [rebase](branch-rebase.md) dialog shows its plan. |
| The pull would lose a change that is not committed | Refused, with the names of the files. |
| The server does not have the upstream any more | Refused. |
| A fetch of the project is in progress | Nothing. |

- The fetch is for the remote of the upstream, such as `origin` or `fork`.
- The spinner of [Fetch](remote-fetch.md) shows during the fetch.
- A notification gives the number of the new commits, and the old commit of the branch.
- A double-click on the button does not switch the branch.

## Examples
Good: `feat/login` is in the main worktree and shows `↓ 2`. The user clicks: "Pulled feat/login: 2
commits. It was at 1a2b3c4d", and the files are up to date.

Bad: `feat/cart` shows `↑ 1 ↓ 1`, and a click makes a merge commit without a question. The dialog must ask
to confirm the rebase.
