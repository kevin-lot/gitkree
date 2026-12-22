# Delete a branch of origin
- Date: 2026-12-22
- Status: accepted

## Context
A merged branch stays on `origin`. The user wants to remove it without a terminal, and without a risk for the
commits of the team.

## Feature
During the drag of a branch of `origin`, the third button of the sidebar is "Delete on origin". A drop opens a
dialog. The decision is [0020](../decision/0020-delete-a-branch-of-origin.md).

| The dialog shows | When |
|---|---|
| "No commit is lost" | The other branches of `origin` have all the commits. |
| The number of the lost commits, and the local branch that keeps them | A local branch has the last commit. |
| The number of the lost commits, and "No local branch keeps them" | Only this branch has them. |
| Why the deletion is refused | It is the main branch, `origin` does not have the branch any more, or the fetch fails. |

- "Delete on origin" is off until the user types the name of the branch, without `origin/`.
- The local branch stays, also in a worktree.
- The dialog fetches `origin` first. The spinner of [Fetch](remote-fetch.md) shows during this fetch and
  during the deletion.
- A drop during a fetch or a push opens no dialog: a notification tells to wait.
- When a person pushed on the branch since this fetch, the deletion is refused and nothing changes.
- A branch of a different remote cannot be deleted: its button is off.

## Examples
Good: `feat/login` is merged. The user drops `origin/feat/login` on "Delete on origin", types `feat/login`,
and clicks. The branch of `origin` goes away, and the local `feat/login` stays.

Bad: a drop deletes the branch at once, or after Enter only.
