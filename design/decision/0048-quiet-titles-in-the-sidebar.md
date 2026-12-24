# 0048. Quiet titles in the sidebar
- Date: 2026-12-24
- Status: accepted

## Context
The title of a section was bold and white, with an icon, and its branches were gray. The user looks for a branch, and the
eye found the titles first. The main worktree had the name of its folder, which was the name of the project a second
time. The icons were also not under the name of the project: the drawing of the house starts 2 px after its place.

## Decision
- A title is a small gray text on a very light background (`theme::band`), from one side of the sidebar to the other. It
  has no icon.
- The names of the branches have the color of the texts.
- Each worktree keeps its own title. The main one has the title "main worktree", and a linked one has the name of its
  folder.
- The title of a remote is its name, then "branches": "origin branches".
- The name of the project, the titles and the dots start at the same place. Nothing is indented.
- The background of the titles divides the sections: there is no line between them.

## Other options
- The branches indented under their title: the names lose 24 px, and the titles still stand out.
- The titles indented, and not the branches: a title looks like a part of the branch above it.
- One group "worktrees", with the folder on a line under each branch: the user wants a title for each worktree.

## Consequences
- The icons of the house, the link, the laptop and the cloud are removed. A tooltip on the title tells that it is a
  worktree, with its folder.
- A new section uses `section_title`, then `rows`.
