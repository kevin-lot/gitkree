# 0008. Stage and unstage the files of a worktree
- Date: 2026-12-21
- Status: accepted

## Context
The app showed the staged and the unstaged files, but it could not move a file from one list to the
other. After a soft reset ([0007](0007-reset-a-branch-soft.md)), all the changes are staged: the
user had to run `git restore --staged` in a terminal to split them again.

## Decision

### The writes
- "Stage" puts the text of the file on the disk in the index, as `git add`. A file that is not on
  the disk leaves the index, as `git rm --cached`.
- "Unstage" puts the text of the last commit back in the index, as `git restore --staged`. Before
  the first commit, the file leaves the index.
- A renamed file moves with its two paths.
- Only the index changes: the files on the disk stay.

### The scope
- One file: the button of its row.
- All the files of a list: "Stage all" or "Unstage all" in the title of the list. The worker reads
  the list again before the write: a file that changed after the last load is in it too.
- Each worktree has its own index: the order names the folder of the worktree.

### The safety
- A file whose `filter` attribute has a driver with `clean` or `process`, such as Git LFS, is
  refused: libgit2 does not run the drivers, and the index would get the file as it is on the disk.
  Nothing changes then.
- libgit2 writes the index with its lock file: when an other program holds `index.lock`, git
  refuses, and the notification says so.
- A file in conflict can be staged, as `git add` does: it marks the conflict as resolved.

### The place
`gitkree-core/src/stage.rs` does it with `git2`, without a `git` process. The worker runs it, then
loads the project again. A refusal shows in a notification. A change that works shows in the lists.

## Other options
- Stage the lines of a file (hunks): a different feature, with its own decision.
- Run `git add` in a process: the app runs no `git` process (0001).

## Consequences
- The app writes the index of each worktree. It still makes no commit.
- A new write of the index (a hunk, a discard of the changes on the disk) needs a new decision.
