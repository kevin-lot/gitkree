# Commit
- Date: 2026-12-22
- Status: accepted

## Context
The user stages the files in the app. The commit is the next step, and it needed a terminal. See
[0015](../decision/0015-commit-the-staged-files.md).

## Feature
The uncommitted changes of a worktree have a form above the lists of the files
([0043](../decision/0043-the-commit-form-above-the-files.md)). It is always there: a staged file does not move the
lists.

- A field for the message, the same as the one that [changes a message](commit-details.md). The blue button "Commit",
  on the right, or Ctrl+Enter commits.
- A long message makes the field higher, up to a limit. A low window makes the field lower: the lists stay visible.
- The box "amend" and the branch that gets the commit are on the left of the button.
- During the commit, a spinner shows, and the field and the button are off. The buttons that stage and
  unstage are not there: a change of the index would go in the commit.
- After the commit, the field is empty, and the notification gives the short id and the branch.
- Each worktree has its own message. It stays when the user selects something else, but not after a
  restart.

### Amend
The box "amend" adds the staged files to the last commit, as `git commit --amend`.

- The field gets the message of the last commit, and the button becomes "Amend". Without the box, the message
  of the new commit comes back.
- A warning shows when a remote has the commit.
- The notification has the button "undo": the old commit comes back, and the files are staged again.
- A branch without a commit does not have the box, except to leave an amend that started before.

### Refusals
| Case | Result |
|---|---|
| No staged file | The button is off, and its tooltip tells why, as in the next two cases. |
| An empty message | The button is off. |
| A worktree without a branch | The button is off. |
| A merge or a rebase in progress | Refused: "finish it with git". |
| An amend, when the last commit is a different one now | Refused: the user checks the box again. |
| A staged submodule | Refused: the list does not show it. |
| A hook fails, or git cannot sign | The messages show under the button. The message of the commit stays. |

## Examples
Good: the user stages two files, writes "fix: a" and "Enter" two times, then the description, and
presses Ctrl+Enter. The hooks run, and the new commit is at the top of the graph.

Bad: the pre-commit hook finds an error, and the message of the user is lost. The app keeps it: the user
corrects the file, stages it again, and clicks "Commit".
