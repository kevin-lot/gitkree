# Remotes
- Date: 2026-12-24
- Status: accepted

## Context
The fetch, the pull and the push needed a terminal, in the folder of each branch.

## Feature

### Fetch
"fetch" on the title of the open project fetches each remote, and removes the branches that a server does not have any
more. A remote that fails does not stop the others.

A fetch of `origin` makes the local tags the same as the ones of `origin`: see [the tags](commit-actions.md#tags).

### Automatic fetch
The app also fetches the open project by itself, with the same result as a click on "fetch":

| Case | Fetch |
|---|---|
| The user opens a project, or starts the app | At once, if the last fetch of the project started 5 minutes ago or more. |
| The project stays open | Every 5 minutes. |
| The window does not have the focus | None. It starts when the user comes back, if the 5 minutes are over. |
| A project that is not open | None. |

It is silent: only the spinner shows it. It gives no notification, also when it fails, for example without the network. The
footer keeps the last command of the user. The errors show only after a click. No fetch of the app writes `FETCH_HEAD`: it
stays the one of the last fetch in a terminal.

### Queue
The fetch, the pull, the push, and the actions on a branch or a tag of a remote use the network. A click on one of them is
never refused:

- Each project has one queue. The actions run one at a time, in the order of the clicks.
- The projects do not wait for each other.
- Two clicks on "fetch" are two fetches. An action that fails does not stop the next ones.
- A spinner replaces the cloud of "fetch" until the end of the last action. The word stays, and the user can click it.
- A dialog that starts with a fetch opens at once, and its fetch waits for its turn.
- The actions that wait are lost when the user closes the app.

### Pull
`↓ 5` is a button. It fetches the remote of the upstream first.

| Case | Result |
|---|---|
| No commit of its own | The branch and its files move forward. |
| Commits of its own, `↑ 2 ↓ 5` | The [rebase](branches.md#rebase) dialog opens with its plan. |
| The pull would lose a change that is not committed | Refused, with the names of the files. |

### Push
`↑ 2` is a button. Under the pointer, a word tells what it does.

| Case | Word | Result |
|---|---|---|
| Only commits to push | `push` | The push, to the remote of the upstream. |
| Commits to pull too | `pull first` | The pull, with its rebase to confirm. |
| Pushed commits that a rebase wrote again | `force push…` | A dialog gives the commits that the remote loses and gets. |

- The main branch never has `force push…`.
- A branch whose upstream has a different name is refused.
- The hook `pre-push` runs in the worktree of the branch, or in the main worktree when none has it.

### Pull requests
With an `origin` on GitHub, the row of a pushed branch has a link. It shows in gray when the pointer is on the row. With
the pointer on the link, a word tells what the click does. The page opens in the browser.

| Branch | Link | Under the pointer |
|---|---|---|
| With a pull request | `#42` | `open #42` |
| Without a pull request | `PR` | `create PR` |
| The main branch, or a branch that is not on `origin` | None | |

- The app reads the numbers with git, after each fetch, pull and push. They stay after a restart. A project has no link
  before the first read.
- The access is the one of the fetch: a private project needs no token.
- The pull request of a branch is the last one with the same last commit. git does not tell if it is closed: its number
  stays until the branch gets a new commit, or is deleted on GitHub.
- An error of this read does not make the fetch or the push fail. The last numbers stay.
- The pull requests of a fork are not found: their numbers are in the other repository.

### Delete a branch
- The dialog fetches the remote, then gives the number of the commits that are lost, and the local branch that keeps
  them.
- When the remote does not have the branch any more, for example after the merge of its pull request, the dialog tells it
  and has only the button "Close". The branch leaves the list.
- The field for the name shows after the fetch, when there is a branch to delete.
- The user types the name of the branch, then clicks "Delete on origin". Enter does not delete.
- The local branch stays. The main branch cannot be deleted.
- When a person pushed on the branch since the fetch of the dialog, the deletion is refused.

### URL of origin
"edit url" shows during a drag of the title "branches". Without `origin`, the title of the open project has the
word "add origin". The app does not test the URL, and no text shows it: it can have a password.

## Examples
Good: during a long fetch, the user clicks `↑ 2` on `feat/login`, then `↓ 5` on `shop`. The push starts at the end of the
fetch, and the pull at the end of the push.

Good: the user goes from `shop` to an other project, then back after 1 minute: no new fetch.

Bad: the user works in the train, and a notification tells every 5 minutes that the network is not there.

Good: the user rebases `feat/login`, which is already pushed. The row shows `↑ 3 ↓ 1`, and the button is `force push…`.

Bad: a colleague pushed a commit on `feat/cart`, and the button is `force push…`: the push would lose this commit. The
button must be `pull first`.
