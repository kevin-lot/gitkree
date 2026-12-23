# Sidebar items
- Date: 2026-12-22
- Status: accepted

## Context
The user wants to see the history of any branch in the graph, also of a remote branch such as
`origin/main`, and not only of a worktree. A tree of the branches gave too much information for
now. A flat list hid that a worktree has one branch, and that a branch is in one worktree.

## Feature
### Projects
The sidebar is an accordion: only the active project is open. A click on the title of a project makes
it active, and closes the others. A click on the title of the open project does not close it.

- The open project is in one frame, from its title to its last remote
  ([0023](../decision/0023-one-frame-for-the-open-project.md)). A closed project is one line.
- The name has the same look when the project is open or closed. No mark is before it: the frame shows the state.
- The title takes the width of the sidebar. The one of the open project has a soft blue background, and the
  button ["fetch"](remote-fetch.md) is on its right.
- The title of a project with an error has the error color: the error shows when the project is open.
- The first width of the sidebar is 380 px. Its lowest width shows the names of the active project
  without a cut, between 320 px and 520 px. The user can make it wider.
- The width that the user chose [stays](../decision/0032-save-the-widths-of-the-panels.md). A project with longer names
  makes the sidebar wider, and the next project brings the chosen width back.
- A drag of the title of a project changes the order of the projects. A blue line shows its new place, and the name
  follows the pointer. A drop out of the sidebar, or `Esc`, changes nothing. Near the top or the bottom of a long list,
  the list scrolls.
- The button "Add repository…" and the gear are at the top of the sidebar, and stay there when the list scrolls. The line
  below them is at the height of the one of the [titles of the graph](graph-titles.md).
- The projects touch the two sides of the sidebar: lines divide the sections.
  The window has no toolbar.

### Items
The open project shows sections, in this order, with a line between them. In a section, the items have the order by name (case does
not count). The [worktree slots](worktree-slots.md) give the reason of this layout.

| Section | Content | Icon |
|---|---|---|
| Main worktree | The name of its folder, which stands out, then its branch. | Phosphor `house` before the name of the folder |
| Each linked worktree | The same. | Phosphor `link` before the name of the folder |
| Local branches | The title "local branches", then the local branches that no worktree has. | Phosphor `laptop` before the title |
| Each remote | The name of the remote, which stands out, then its branches without this name. | Phosphor `cloud` before the name of the remote |

- A local branch that is checked out is not in "local branches": it is under the name of its worktree.
- `origin` is the first remote, then the others by name. `feat/cart` of the remote `fork` shows as `feat/cart` in
  the section `fork`. The branches of a deleted remote keep their section.
- A section without an item does not show: a remote without a branch has no section. A worktree whose folder is
  missing has no section.
- A worktree without a branch shows "detached at <short id>", with the Phosphor `warning` icon in the
  warning color. A worktree without a commit shows "no commit".
- The tags are not items.
- The icons and the dots have one column, with the same center, and the names have the next one.
- The title of a linked worktree and the one of `origin` have no background under the pointer: a click on them does
  nothing. The shape of the pointer tells that a drag is possible.

The icons come from the Phosphor icon font (crate `egui-phosphor`, regular weight).

### Row
A row shows a dot in the color of the branch in the graph (see [branch colors](branch-colors.md)), then the
name of the branch in gray. On its right, it shows these counts. A count of zero does not show.

| Count | Rows | Meaning |
|---|---|---|
| pencil (Phosphor `pencil-simple`) | The branch of a worktree | The files that are not committed. |
| `↑` | A local branch with an upstream | The commits to push: see [branch divergence](branch-divergence.md). A click [pushes](branch-push.md) them. |
| `↓` | A local branch with an upstream | The commits to pull. A click [pulls](branch-pull.md) them. |

- The arrows compare with the upstream in all the sections. The distance to the main worktree is in the
  tooltip of the branch of a linked worktree.
- The tooltip also gives the kind of the item, the folder of a worktree, and the counts in words.
- A click on the row shows the last commit of the item.
- The sidebar has no menu: a [drag and drop](worktree-slots.md#drag-and-drop) does the actions of a branch.
- The word "remove" shows on the line of the open project under the pointer. It takes the project out of the list, and its
  folder stays.
- The folder of the project opens from the [footer](footer.md).

### Labels of the graph
| Label | Look |
|---|---|
| Branch of a worktree | A text and a frame, in the color of the branch. |
| Other local branch, branch of a remote | A text in the color of the branch. |
| Tag | An underlined text on the right of the row, before the age. |

When a commit has more than one branch, the row shows the branch of a worktree first, then a local one.
A label has no icon and no background. It is as wide as its text, up to a limit.

The look of the app is in [0021](../decision/0021-the-look-of-the-app.md), and the one of the graph in
[0026](../decision/0026-the-look-of-the-graph.md).

## Examples
Good: the section of the linked worktree `shop-cart` shows `feat/cart`, a pencil with 3, `↑ 1` and `↓ 2`.
`feat/cart` is not in the section of the local branches: it is in one place only.

Bad: the same icon shows a worktree and a branch. The user does not see that the two are different
things.

Bad: a clean worktree shows "clean", and a branch that is up to date shows `↑ 0`. The user reads texts
that ask for nothing.
