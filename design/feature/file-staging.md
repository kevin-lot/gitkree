# File staging
- Date: 2026-12-21
- Status: accepted

## Context
After a soft reset, all the changes are staged. The user must be able to split them again, and to
stage the files of the next commit, without a terminal. See
[0008](../decision/0008-stage-and-unstage.md).

## Feature
The uncommitted changes of a worktree have two lists: "Not staged", then "Staged".

### Buttons
| Place | "Not staged" | "Staged" |
|---|---|---|
| The row of a file | ⊕ "Stage": the file goes to "Staged". | ⊖ "Unstage": the file goes to "Not staged". |
| The title of the list, on the right | "stage all" | "unstage all" |

- A click on the row, after its button, shows the diff of the file, as before.
- The files on the disk do not change.
- A file that is staged, then changed again, is in the two lists: "Stage" puts its last text in the
  index.

### Refusals
| Case | Result |
|---|---|
| A file with a filter driver, such as Git LFS | Refused: "stage it with git". Nothing changes. |
| An other program holds the lock of the index | Refused: "git refuses". |

A refusal shows in a notification. A change that works only moves the files in the lists.

## Examples
Good: after a soft reset of two commits, the user clicks "unstage all", then stages the files of the
first new commit one by one.

Bad: the user stages a file of Git LFS, and the index gets the large file in place of its pointer.
The app refuses this file.
