# Commit
- Date: 2026-12-24
- Status: accepted

## Context
The user had to run `git status` in each worktree to find the work that is not committed, then stage and commit it in a
terminal.

## Feature
A click on "Uncommitted changes" in the graph shows the worktree on the right: the form, then two lists of files.

### Lists
| List | Comparison | Button of a file | Button of the list |
|---|---|---|---|
| Not staged | The disk and the index | ⊕ stages it | "stage all", "discard all" |
| Staged | The index and the last commit | ⊖ unstages it | "unstage all" |

- A file that is staged, then changed again, is in the two lists, with a different diff in each one.
- A file in conflict is in the list "Conflicts": see [the conflicts](conflicts.md). To stage it marks it as resolved.
- The changes in a submodule do not show.
- A file with a filter driver, such as Git LFS, cannot be staged.
- To stage or to unstage never changes the files on the disk.

### Discard
The arrow at the end of a row of "Not staged" discards the changes of the file. It shows only under the pointer.
"discard all", on the left of "stage all", does the same for all the files of the list. A dialog tells what each file
becomes, with a red button that needs a click: there is no undo.

| File | Result |
|---|---|
| Changed or deleted | It goes back to the last commit. |
| Changed or deleted, with staged changes | It goes back to its staged version. |
| New | It leaves the disk. |

A staged file and a file in conflict have no arrow. With a conflict, the list has no "discard all". The staged changes
stay: to discard all the work, the user clicks "unstage all", then "discard all".

gitkree checks each file before the first write: when it refuses one, no file changes.

### Form
- The form is always there: a staged file does not move the lists.
- "Commit" or Ctrl+Enter commits the staged files. The hooks run, and git signs when the config asks for it.
- The branch that gets the commit is next to the button.
- "Stash" puts the staged files in a [stash](stash.md), and the message is optional.
- During the commit, the form and the buttons that stage or discard are off.
- Each worktree has its own message. It stays after a failure, and when the user selects something else, but not after a
  restart.

### Amend
The box "amend" adds the staged files to the last commit, and the field gets its message. A warning shows when a
remote has the commit. The notification has an [undo](commit-actions.md#undo).

### Refusals
| Case | Result |
|---|---|
| No staged file, an empty message, or a worktree without a branch | The button is off, and its tooltip tells why. |
| A merge or a rebase in progress | Refused: "finish it with git". |
| A staged submodule | Refused: the list does not show it. |
| A discard, and the state of the file changed since the question | Refused: the dialog told another result. |
| A discard after `git add --intent-to-add` | Refused: the index has no text, and the file would become empty. |
| A discard of a changed file with a backslash in its name, with a `working-tree-encoding`, or whose old text is not in the repository | Refused: libgit2 cannot write it. |
| A discard, and something that git does not track is in the way, a filter with a driver, or a sparse checkout | Refused, except for a new file with a filter or a sparse checkout. |
| A hook fails, or git cannot sign | The messages show under the button. |

### Refresh
The app reads the worktrees of the active project again every 5 seconds when the window has the focus, and at once
when the window gets the focus.

## Examples
Good: after a soft reset of two commits, the user clicks "unstage all", then stages the files of the first new commit
one by one.

Good: `cart.rs` has a staged change and a test line. The user discards the file: the staged change stays, and the test
line goes away.

Bad: the pre-commit hook finds an error, and the message of the user is lost.
