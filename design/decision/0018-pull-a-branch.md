# 0018. Pull a branch
- Date: 2026-12-22
- Status: accepted

## Context
The sidebar shows the commits to pull of each branch, as `↓ 5`, but the user had to pull in a terminal, in
the worktree of the branch. The fetch runs in the app ([0014](0014-run-git-for-the-network.md)), and the app
can already move a branch forward or rebase it ([0005](0005-rebase-a-branch-in-memory.md)).

## Decision

### The steps
- A pull always fetches `origin` first, as "Fetch" does. `git2` then moves the branch: `git pull` does not
  run.
- A branch without a commit of its own moves forward, without a question.
- A branch with commits of its own opens the dialog of the rebase onto its upstream. The dialog opens at
  the click and shows "Fetching origin…": a dialog that opens late would take the Enter of the graph.
- When the fetch shows that the branch has commits of its own, the pull stops and tells it. The next click
  opens the dialog.

### The files
- The changes that are not committed stay when the branch moves forward. When the pull would lose one of
  them, it is refused and nothing changes, as `git pull --ff-only` does.
- A rebase needs a worktree without changes, as in 0005.

### The limits
- Only `origin` is fetched. A branch whose upstream is on a different remote is refused.
- One fetch at a time for each project. The fetch runs in its thread, and the worker writes the branch.

## Other options
- Run `git pull`: it works only on the branch of a worktree, and it can stop with a conflict halfway.
- A merge in place of the rebase: the app makes no merge commit.
- Pull without a fetch: the count can be old, and the user would think that the branch is up to date.

## Consequences
- The settings `pull.rebase` and `branch.<name>.rebase` have no effect in the app.
- The push can ask to pull first, with the same action.
