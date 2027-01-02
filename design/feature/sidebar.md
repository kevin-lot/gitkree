# Sidebar
- Date: 2026-12-24
- Status: accepted

## Context
git has two rules that the user does not see: a worktree has one branch at a time, and a branch is in one worktree only.
The user finds them when git refuses a checkout. The sidebar shows a worktree as a slot that holds one branch: the rules
become visible.

## Feature

### Projects
- The sidebar is an accordion: a click on the title of a project opens it, and closes the others.
- The title of a project has a background: blue for the open project, gray for the others. The titles of the sections
  have none, so that a project stands out more than a worktree.
- The open project has the button ["fetch"](remotes.md#fetch) on the right of its title. A project with an error has a
  title in the error color.
- A drag of the title of a project changes the order of the projects. During the drag, "dragged" takes the place of
  the buttons of its title.
- The cursor tells what a place does: a finger for a click, an open hand for a drag alone, an arrow for nothing. Thus
  the title of the open project has an open hand, and its buttons have a finger.
- The word "hide" shows on the title under the pointer. See [Hidden projects](#hidden-projects).
- The sidebar is wide enough for the names of the open project, up to a limit. The width that the user chose stays after
  a restart.

### Bottom
"Folders…" is at the bottom left. The [menu](window.md#menu), on Linux only, and the gear are at the bottom right. They
stay there when the list scrolls. The top and the bottom have the same height and the same space on each side.

### Folders
The projects are the git repositories of the folders that the user chose. "Folders…" opens the list of these folders.
A project is a repository that is directly in one of them.

| Case | Result |
|---|---|
| `~/dev/shop` is a repository, and `~/dev` is in the list | `shop` is in the sidebar. |
| `~/dev/old/kata` is a repository | It is not in the sidebar: the scan reads one level only. The user adds `~/dev/old`. |
| `~/work` is in the list, and is a repository too | Only the repositories in it are in the sidebar, as for each folder. |
| The user adds `~/dev/shop`, a repository with no other one in it | The dialog shows "0 repositories". |
| A linked worktree, a submodule or a symbolic link is in the folder | It is not a project. |
| The main worktree of a repository is in another folder (`core.worktree`) | It is not a project. |
| A new repository in a folder | It comes at the end of the sidebar. |
| A repository leaves its folder | It leaves the sidebar. |
| The app cannot read a folder, for example on a disk that is not there | Its projects stay. |

- The dialog shows the number of repositories of each folder. A cross removes a folder from the list: the folder stays
  on the disk.
- A folder of the home folder starts with `~`: the end of a long path stays in the dialog.
- The app reads the folders when it starts, after "Save", and each time that the window gets the focus.
- A drop of a folder on the window, or `gitkree <folder>`, opens the dialog with this folder: "Save" adds it. For a
  project of the sidebar, it opens the project. For a repository of a folder of the list, it opens it too, also when it
  is new or hidden.

### Search a project
The field "Find a project" is at the top, and stays there when the list scrolls. A text shows only the projects
whose name has it. The case does not count, and the text has the same mark as in the [graph](graph.md#search).

| Gesture | Result |
|---|---|
| Ctrl+P (Cmd on macOS) | The field gets the focus, with its text selected. |
| Enter in the field | The first project of the list opens. |
| Esc, or the cross | The text goes away, and the full list comes back at the open project. |

- The hidden projects that have the text show under the others, with "show". The text stays after a "show", for the next
  one.
- The open project leaves the list too when it does not have the text. Its graph stays.
- During the search, a drag cannot change the order of the projects.
- Out of the field, Esc closes the diff first, then the search of the graph, then this one.
- The text does not stay after a restart.

### Hidden projects
- "hide" removes the project from the list, without a confirmation. A project with an error has it too.
- The line "2 hidden" is at the end of the list, only when a project is hidden. A click shows their names in gray.
- "show" on a name puts the project back, at the end of the list.
- A hidden project stays hidden after a restart. The app does not load it, and does not fetch it.

### Sections
The open project shows these sections, in this order. In a section, the branches have the order of their names.

| Section | Title | Rows |
|---|---|---|
| Main worktree | "main worktree" | Its branch. |
| Each linked worktree | The name of its folder | Its branch. |
| Stashes | "stashes" | The [stashes](stash.md) of all the worktrees. |
| Branches | "branches" | The other local branches, and the branches of the remotes. |

- A local branch that is checked out is only under the title of its worktree.
- In "branches", a folder shows a local branch, and a cloud shows a branch of a remote. When the two have the same name,
  the local one is first.
- A branch of `origin` shows without the name of the remote. The other remotes keep it: `fork/feat/cart`.
- A section without a row does not show, but "branches" shows when there is an `origin`: its title has a
  [drag](#drag-and-drop). The tags are not in the sidebar.
- A worktree without a branch shows "detached at <short id>", in the warning color.
- A worktree whose folder is missing stays, because git keeps its branch. Its title is in the error color, with "prune"
  on its right. The message "folder is missing" is above its branch.
  - "prune" forgets this worktree, and its branch goes to "branches". A locked worktree has no "prune".
  - It has no drag, and accepts no drop.

### Rows
A row has a dot, its name, then its counts. In "branches", the icon takes the place of the dot. The two have the
[color of the branch](graph.md#colors). A count of zero does not show.

| Count | Meaning |
|---|---|
| Pencil | The files that are not committed in the worktree. |
| Warning | The [conflicts](conflicts.md#sidebar-and-graph) to resolve. It takes the place of the pencil. |
| `↑ 2` | The commits to push. A click [pushes](remotes.md#push). |
| `↓ 5` | The commits to pull. A click [pulls](remotes.md#pull). |
| `#42`, `PR` | The [pull request](remotes.md#pull-requests). It shows only under the pointer, on the left of the counts. |

- The arrows compare the branch with its upstream, since the last fetch. A branch without an upstream has none.
- The tooltip gives the folder, the counts in words, and the distance to the main worktree.
- Under the pointer, a row [lights its history](graph.md#branch-under-the-pointer) in the graph.
- A click on a row shows its last commit. A double-click [switches](branches.md#switch) the main worktree.
- The sidebar has no menu: a drag does the actions of a branch.

### Drag and drop
The screen tells the result before the drop:
- A grip shows on the left of each thing that the user can drag, under the pointer and during its drag. "main worktree"
  and "stashes" have none.
- Each place that accepts the drop shows the name of the action, from the start of the drag.
- Buttons show under the branches. For a commit, they show over the graph, in the place of its titles.
- A button that is off is gray. With the pointer on it, the reason is under the name that follows the pointer.
- During each drag, the pointer near the top or the bottom of the sidebar scrolls it: the places out of the view come
  into it. A drag of a project does it too.

| Drag | Drop on | Result |
|---|---|---|
| A branch that no worktree has | The title of a worktree | The [switch](branches.md#switch) of this worktree. |
| A local branch | A different branch, also of a remote | The dialog of the [rebase](branches.md#rebase). |
| A branch | "new branch", "new worktree" | The dialog of the [name](branches.md#create). |
| A local branch | "rename", "set upstream" | The dialog of the [setting](branches.md#settings). |
| A branch | "delete branch" | A confirmation: [local](branches.md#delete), or on its [remote](remotes.md#delete-a-branch). |
| The title of a linked worktree | "remove worktree" | A confirmation. The branch stays. |
| A stash | The title of a worktree | The worktree gets its [changes](stash.md#actions). |
| A stash | "drop stash" | A confirmation. |
| The title "branches" | "edit url" | The dialog of the [URL](remotes.md#url-of-origin). |
| Commits of the graph | A local branch that does not have them | A [cherry-pick](commit-actions.md#cherry-pick). |
| One commit of the graph | "new branch", "new worktree", "new tag" | The dialog of the name, empty. |
| One commit that has a tag | "delete tag" | A confirmation, with the [name](commit-actions.md#tags). |

A remote branch counts as its local branch: when a worktree has `feat/cart`, `origin/feat/cart` cannot go into a
worktree.

## Examples
Good: the section `shop-cart` shows `feat/cart`, a pencil with 3, `↑ 1` and `↓ 2`. The local
`feat/cart` is not in "branches": it is in one place only.

Bad: a clean worktree shows "clean", and a branch that is up to date shows `↑ 0`. The user reads texts that ask for
nothing.
