# Stash
- Date: 2026-12-25
- Status: accepted

## Context
A switch or a rebase needs a clean worktree, and the work in progress is not always ready for a commit.

## Feature
All the worktrees of a project share the stashes: a stash of `shop-login` can go into `shop-cart`.

### List
The section "stashes" of the [sidebar](sidebar.md) has the last stash first. A row shows the message, the branch and the
age. Without a message, it shows `WIP` and the last commit of the branch, as git.

A click shows the branch, the date and the files of the stash on the right. A click on a file shows its
[diff](file-diff.md). New files that git did not track (`git stash -u`) are not in the list: a text tells it.

### Actions
| Action | Gesture | Result |
|---|---|---|
| Stash | The button "Stash" of the [commit form](commit.md#form) | The staged files go in a stash, with the message of the form if it has one. The other changes stay. |
| Apply | A drag of the stash on the title of a worktree | The worktree gets the changes. The stash stays. |
| Drop | A drag of the stash on "drop stash" | A confirmation. The notification gives the command that brings the stash back. |

### Refusals
Nothing changes after a refusal.

| Action | Case |
|---|---|
| Stash | No staged file, or an amend: the button is off. |
| Stash | A staged file that also has changes that are not staged, a staged submodule, or no commit yet. |
| Stash, apply | A merge or a rebase in progress. |
| Apply | A commit in progress in the worktree: its hooks run, and the new files would go in the commit. |
| Apply | A conflict with the last commit or with the staged files. Without other changes, it can [start anyway](conflicts.md). |
| Apply | The stash changes a file with changes that are not staged, or creates a file that exists. |

## Examples
Good: the user stages `login.rs`, writes "new form" and clicks "Stash". Later, they drag "new form" on `shop-cart`, look
at the result, then drop the stash.

Bad: a stash has a conflict, and `<<<<<<<` is in the files before the user agrees.
