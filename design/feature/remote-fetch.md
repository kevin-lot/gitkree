# Fetch
- Date: 2026-12-22
- Status: accepted

## Context
The distance of a branch to its upstream uses the local copy of the remote branch. The user had to run
`git fetch` in a terminal to get the true numbers.

## Feature
The title of the open project has a button "Fetch" on its right. It shows only when the
project has a remote, also before the first fetch.

- A click fetches each remote, as `git fetch --all --prune` ([0022](../decision/0022-act-on-each-remote.md)).
- A spinner replaces the button until the end. The user can continue to work.
- A notification gives the number of the remote branches that changed. A remote that fails does not stop the others: the
  notification gives its name and the error of git.
- The graph, the remote branches and the [distances](branch-divergence.md) then change.
- The app never fetches by itself.

## Examples
Good: a colleague pushed a commit on `main`. The user clicks "Fetch": the notification tells "Fetched: 1
branch changed", and `main` shows `↓1`.

Bad: the key has a passphrase and no agent has it. The app must not wait for an answer that the user
cannot give: the notification shows the error of git.
