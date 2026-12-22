# Delete a branch of a remote
- Date: 2026-12-22
- Status: accepted

## Context
A merged branch stays on its remote, such as `origin`. The user wants to remove it without a terminal, and without a risk for the
commits of the team.

## Feature
A drop of a branch of a remote on "delete branch" opens a dialog, with the name of the remote in its title. The
decisions are [0020](../decision/0020-delete-a-branch-of-origin.md) and [0022](../decision/0022-act-on-each-remote.md).

| The dialog shows | When |
|---|---|
| "No commit is lost" | The other branches of the remote have all the commits. |
| The number of the lost commits, and the local branch that keeps them | A local branch has the last commit. |
| The number of the lost commits, and "No local branch keeps them" | Only this branch has them. |
| Why the deletion is refused | It is the main branch, the remote does not have the branch any more, or the fetch fails. |

- The button "Delete on origin" of the dialog is off until the user types the name of the branch, without
  `origin/`. For a branch of `fork`, it is "Delete on fork".
- The local branch stays, also in a worktree.
- The dialog fetches the remote first. The spinner of [Fetch](remote-fetch.md) shows during this fetch and
  during the deletion.
- A drop during a fetch or a push opens no dialog: a notification tells to wait.
- When a person pushed on the branch since this fetch, the deletion is refused and nothing changes.
- A branch of a remote that the project does not have any more cannot be deleted: the button is off.

## Examples
Good: `feat/login` is merged. The user drops `origin/feat/login` on "delete branch", types `feat/login`,
and clicks. The branch goes away from `origin`, and the local `feat/login` stays.

Bad: a drop deletes the branch at once, or after Enter only.
