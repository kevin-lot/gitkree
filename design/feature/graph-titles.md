# Titles of the graph
- Date: 2026-12-22
- Status: accepted

## Context
The graph has five columns, and nothing told what each one shows.

## Feature
The first line of the graph gives the titles of the columns: `branch`, `graph`, `message`, `tag` and `age`.

- The titles are gray, with a line below them.
- They stay in the view when the user scrolls down. A horizontal scroll moves them with their columns.
- `tag` shows only when the project has a tag.
- A column is as wide as its title at least.
- The line below them is at the height of the first line of the details, on the right.
- During the drag of one commit, the buttons "new branch", "new worktree" and "new tag" take their place, from the left.
  Each button is as wide as its text, and the rows do not move. In a small window, a button without space goes on the next line, over the rows. See [worktree slots](worktree-slots.md#drag-and-drop).

## Examples
Good: the user goes to a commit of last year, and the titles are still over the columns.

Bad: a project has one lane, and the title `graph` covers the title `message`.
