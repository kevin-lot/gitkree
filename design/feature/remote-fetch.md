# Fetch
- Date: 2026-12-22
- Status: accepted

## Context
The distance of a branch to its upstream uses the local copy of the remote branch. The user had to run
`git fetch` in a terminal to get the true numbers.

## Feature
The title "Remote" of the open project has a button "Fetch" on its right. It shows only when the
project has an `origin`, also before the first fetch.

- A click runs `git fetch --prune origin` ([0014](../decision/0014-run-git-for-the-network.md)).
- A spinner replaces the button until the end. The user can continue to work.
- A notification gives the number of the branches of `origin` that changed, or the error of git.
- The graph, the remote branches and the [distances](branch-divergence.md) then change.
- The app never fetches by itself.

## Examples
Good: a colleague pushed a commit on `main`. The user clicks "Fetch": the notification tells "Fetched
origin: 1 branch changed", and `main` shows `↓1`.

Bad: the key has a passphrase and no agent has it. The app must not wait for an answer that the user
cannot give: the notification shows the error of git.
