# 0037. Create a tag with a drag
- Date: 2026-12-23
- Status: accepted

## Context
"Create tag…" was in the menu of a commit ([0025](0025-change-the-history-from-the-graph.md)). "new branch" and "new
worktree" also create a thing at a commit, and they are buttons over the graph during its drag
([0034](0034-put-the-buttons-of-a-commit-over-the-graph.md)).

## Decision
- "new tag" is the third button over the graph. A drop opens the same dialog as before.
- In a small window, a button without space goes on the next line, over the rows. The details do not cover it.
- "Create tag…" goes away from the menu: one gesture for one action.
- A commit without an action has no menu. The right-click only selects it.

## Other options
- Keep the two gestures: the menu repeats what the drag does.

## Consequences
- A drag of a commit creates something at this commit, or applies it on a branch. The menu changes the commits of a
  branch.
- 0025 told to put a new action on a commit in `commit_menu.rs`: this stays true only for an action that changes the
  history.
