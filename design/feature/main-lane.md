# Main lane
- Date: 2026-12-15
- Status: accepted

## Context
The layout gave the lanes in the order of the commits. A branch newer than the main branch took
lane 0, and the main branch moved to the right, then back to the left. The user could not find the
main branch at a glance.

## Feature
The commits of the main branch are always in lane 0, the first lane on the left. No other commit is
in lane 0.

### The main branch
The first branch of this list that exists:

1. The local branch with the name of the default branch of `origin` (`refs/remotes/origin/HEAD`).
2. The branch of `origin` with this name.
3. `main`, local then of `origin`.
4. `master`, local then of `origin`.

A repository with none of them has no main lane: the layout is as before.

### The commits of lane 0
- The tip of the main branch, and its first parents. The second parent of a merge is a side branch:
  it has its own lane.
- A branch, uncommitted changes, or a commit newer than the main branch take lane 1 or after. Their
  line joins lane 0 at the first commit of the main branch that they reach.
- The first parent of a commit of the main branch stays in lane 0, also when another branch waits
  for the same commit.
- The commits that are not loaded (after the maximum) have no lane.

## Examples
- Good: a feature branch of 3 commits on `main`. `main` is in lane 0 from its tip down. The feature is
  in lane 1 and joins lane 0 at the tip of `main`.
- Bad: the feature is in lane 0 because its commits are newer, and `main` starts in lane 1.
