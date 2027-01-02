# Graph
- Date: 2026-12-24
- Status: accepted

## Context
The user must find the main branch at a glance, see where the branches leave it, and know the age of the commits.

## Feature

### Main lane
The commits of the main branch are always in lane 0, the first one on the left. No other commit is in lane 0. The main
branch is the first one of this list that exists:

1. The local branch with the name of the default branch of `origin`, then the one of `origin`.
2. `main`, local then of `origin`.
3. `master`, local then of `origin`.

Lane 0 has the last commit of the main branch and its first parents. The second parent of a merge has its own lane.

### Colors
- A commit of the main branch is gray.
- Another commit has the color of the closest branch above it, along the first parents. At the same distance, the first
  branch of the sidebar gives the color. A commit that no branch reaches is gray.
- A local branch and its branch on a remote, with the same name, have the same color.
- Two branches have different colors, as long as there are 12 or fewer. A branch can change its color when a branch
  appears or goes away.
- The colors are soft. With a high contrast, they are strong, and each one is easy to tell from the others.
- A line has the color of its commit. A line that joins the lane of another line takes the color of this lane.
- The line of a branch that a worktree has is thick. The other lines are thin.

### Columns
The titles `branch`, `graph`, `message`, `tag` and `age` stay in the view when the user scrolls down.

- The label of a branch is a text in its color. The branch of a worktree also has a frame, and is the first one of its
  row.
- The message has the summary, then the start of the description in gray, on one line.
- A tag is an underlined text. `tag` shows only when the project has a tag.

### Ages
A thin line between two commits shows an age: the commits below it are older.

| Unit | Marks |
|---|---|
| Hours | 1, 12 |
| Days | 1, 3 |
| Weeks | 1, 2 |
| Months | 1, 3, 6 |
| Years | 1, then one for each year |

- A month has 30 days, and a year has 365 days.
- The first commit has no line above it, only the text of its age.
- The mark is above the first commit that reaches the age. When several ages start there, only the oldest one shows.

### Search
The magnifier at the right end of the titles, or Ctrl+F, opens the search. Its field takes the place of the titles. The
magnifier has a background only under the pointer.

| It reads | How |
|---|---|
| The message | The title and the full description. |
| The people | The names of the author and of the co-authors. |
| The id | Its start, from 4 characters. A shorter text finds too many commits by chance. |
| The branches and the tags | Their short name. |

- The case does not count. The search reads only the commits that the app loaded.
- The graph keeps all its rows. The texts of the other commits are pale, and the lines keep their colors.
- The text found has a background, also in the description on the right.
- A new text selects the first commit that has it, from the selected one. The search goes round.
- `2 / 3` is the place of the selected commit. Without a result, `0 / 0 in 5000 commits` tells how many it read.
- Esc or the cross closes the search. The commit stays selected.

### Branch under the pointer
With the pointer on a branch or a worktree of the sidebar, its history stays lit: the commits of `git log <branch>`. The
texts of the other commits are pale, as for a search, and the rows of the uncommitted changes too. The same rule counts
for the main branch and for a remote branch. The pointer comes before an open search: when it leaves the sidebar, the
search shows again.

### Uncommitted changes
The first rows are "Uncommitted changes (n)": one for each worktree with changes, the main one first. A dashed line in
the color of the branch goes to the last commit of the worktree. A click shows the [files to commit](commit.md).

## Examples
Good: `feat/cart` has 2 commits more than `feat/login`, which has 1 commit on `shop`, the main branch. The 2 commits
have the color of `feat/cart`, the next one has the color of `feat/login`, and `shop` is gray in lane 0.

Good: the pointer is on `feat/login` in the sidebar. Its commit and the commits of `shop` below it stay lit, and the
commits of `feat/cart` are pale. The pointer goes to the graph, and all the texts are lit again.

Good: the user searches `cart`, and presses Enter two times. The third commit about the cart is selected, with its
lines to the other commits.

Bad: the search hides the other commits, and the lines of the graph go to nothing.

Bad: `feat/cart` is in lane 0 because its commits are newer, and the main branch starts in lane 1.
