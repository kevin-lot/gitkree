# Conflicts
- Status: applied

The check [in memory](new-commits.md) finds a conflict before a file changes, and the refusal is the first
answer. The user can then start the action anyway. [The feature](../feature/conflicts.md) tells the steps and
the refusals.

- **The app has the steps, not an editor.** The user resolves the files in their IDE, which compares the
  versions better. To stage a file marks it as resolved.
- **The `git` program does the start, "continue" and "abort"**, in a thread: the hooks can take minutes. The
  state is the one of git, in the `.git` folder, so the user can start in the app and finish in a terminal, or
  the opposite.
- **A rebase, a cherry-pick and a revert have the same steps**: `Operation` (`resolve.rs`), with the state
  that git keeps.
- **A move and a squash in the graph stay refused**: they change the order of the commits, and git has no step
  for them.
- The branch must be in a worktree: the conflicts need files.

## Where git and the app differ

- The rebase ignores `rebase.updateRefs`: the other branches do not move, as in memory.
- "continue" has no editor. A `reword` or a `squash` would lose the text that the user wants to write, so it
  is refused.
- git takes the lines that look like a comment out of a message. At the start of an action, the app gives git
  a comment mark that no line of the messages starts with.
- A revert keeps the message of the user: git writes its own one, and the app replaces it before the commit.
- "abort" takes back all the commits of a cherry-pick, also the ones without a conflict: the user asked for
  one action. It is refused when the branch has a commit that git did not make, because git would leave the
  branch there.
- During a rebase, the HEAD of the worktree has no branch: the app reads the branch in the files of the
  rebase. A cherry-pick moves the branch at each commit: the graph shows the commits before the end.

## A stash

- An apply with a conflict needs a worktree without a change: "abort" is `git reset --hard`, and must delete
  only what the stash gave.
- git does not tell that a conflict comes from a stash. The app remembers it until the conflict is resolved,
  but not after a restart: "abort" is then not there. Not a mark in the `.git` folder: other tools do not know
  it, and it can be old.
