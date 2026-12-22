# 0023. One frame for the open project
- Date: 2026-12-22
- Status: accepted

## Context
In the sidebar, the open project had one card for each worktree and for each remote
([0021](0021-the-look-of-the-app.md)). These cards were not in a frame of the project: the user did not see
that the sidebar is an accordion, and which cards a title opens.

## Decision
- The open project is in one frame, from its name and "Fetch" to its last remote. The first line has the soft
  blue background.
- A line separates the worktrees, the local branches and the remotes, in place of the cards.
- The local branches that no worktree has get the title "local branches", as a remote has its name. It is the term
  of git. Without a title, the user did not understand this section.
- A closed project is one line, without a frame.
- A mark before the name tells the state: Phosphor `caret-right` when closed, `caret-down` when open.
- The [buttons of a drop](0021-the-look-of-the-app.md) are at the bottom of the frame, on one line and in
  lowercase, as the other action words: "new branch", "new worktree" and "delete branch". They have
  no icon.

## Other options
- The cards in the frame of the project: too many borders in 320 px.
- The mark only, without the frame: the end of the project does not show.

- The title "detached branches": in git, only the HEAD of a worktree is detached.
- The title "not checked out": it does not tell that these are branches.

## Consequences
- This replaces the cards of 0021. The other parts of 0021 stay.
- A new part of the open project uses `sidebar::section`: it draws the line and the margins.
