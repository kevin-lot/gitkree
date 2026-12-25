# 0063. Resolve a conflict in the files
- Date: 2026-12-25
- Status: accepted

## Context
A rebase, a cherry-pick, a revert or an apply with a conflict was refused, and nothing changed. The user then did the
same action again in a terminal, only to resolve the conflict. Their IDE already compares the versions well.

## Decision
- **The refusal stays the first answer**: the check in memory ([0054](0054-write-the-commits-again-in-memory.md)) finds
  the conflict before a file changes. The user can then start the action anyway.
- **The app has the steps, not the editor**: the user resolves the files in their IDE, and the app does not open it. To
  stage a file marks it as resolved.
- **The `git` program** does the action, "continue" and "abort". The state is the one of git, in the `.git` folder: the
  user can start in the app and finish in a terminal, or the opposite.
- **These commands run in a thread**, as a commit: the hooks of the user can take minutes.
- **A rebase does not move other branches**: the command ignores `rebase.updateRefs`, as the rebase in memory.
- **A rebase that asks for a message is refused**: "continue" has no editor, so a `reword` or a `squash` would lose the
  text that the user wants to write.
- **A cherry-pick, a rebase and a revert have the same steps**: one type for the three, with the state that git keeps.
- **A revert keeps the message of the user**: git writes its own one, and the app replaces it before the commit.
- **"abort" takes back all the commits of a cherry-pick**, also the ones without a conflict: the user asked for one
  action. It is refused when the branch has a commit that git did not make, because git would then leave the branch.
- **An apply with a conflict needs a worktree without a change**: "abort" is `git reset --hard`, and must delete only
  what the stash gave.
- **git does not tell that a conflict comes from a stash**. The app remembers it until the conflict is resolved, but not
  after a restart: "abort" is then not there.

## Other options
- An editor of conflicts in the app: much work, and the IDE has a better one.
- A mark in the `.git` folder for the stash: other tools do not know it, and it can be old.
- The same for a move and for a squash in the graph: they change the order of the commits, and git has no step for
  them. They stay refused.

## Consequences
- The branch must be in a worktree: the conflicts need files.
- During a rebase, the HEAD of the worktree has no branch. The sidebar shows the branch of the rebase. A cherry-pick
  moves the branch at each commit: the graph shows the commits before the end.
- "stage all" leaves the files in conflict: each one needs a click.
