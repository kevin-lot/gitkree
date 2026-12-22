# 0029. Amend, message in the details, and common diff
- Date: 2026-12-23
- Status: accepted

## Context
The app had no amend: the user made a second commit, then a squash. The change of a message was in the menu of a
right-click, far from the message. And the user saw the changes of one commit at a time only.

## Decision

### Amend
- The form of the commit has the box "amend". It runs `git commit --amend`, so the hooks and the signature work as in
  [0015](0015-commit-the-staged-files.md).
- The order has the id of the commit to replace. The app refuses when it is not the last one any more.
- A pushed commit is permitted, with the warning of the force push.
- The undo is a soft reset: the old commit comes back, and the files of the amend are staged again.

### Message of a commit
- The button "edit" is next to the title of the commit. The text field takes the place of the message, without a dialog.
- "Edit message…" leaves the menu of [0025](0025-change-the-history-from-the-graph.md): one action has one place.
- A refusal keeps the text. After the write, the new commit is selected.

### Common diff
- Several selected commits show one list of files and one diff: from the parent of the oldest to the newest.
- Each commit must be the first parent of the next one. A merge can be one of them.
- Shift+click follows the first parents through a merge. A squash still refuses a merge.

## Other options
- The diffs of each commit, one after the other: a line that changes two times shows two times.
- A diff between two commits that do not follow each other: it also shows, in reverse, what only one side has.
- An amend with libgit2: it does not run the hooks and does not sign.

## Consequences
- `ChangeSet::Commits` is a new source of changes. `CommitRange` gives the files of one or of several commits.
- `rewrite_dialog.rs` has no message of a commit to change: `message_edit.rs` has it.
