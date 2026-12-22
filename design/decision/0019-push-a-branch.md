# 0019. Push a branch
- Date: 2026-12-22
- Status: accepted

## Context
The sidebar shows the commits to push of each branch, as `↑ 2`, but the user had to push in a terminal.
[0014](0014-run-git-for-the-network.md) lets the app run `git push`, and leaves its rules to this decision.
A rebase in the app ([0005](0005-rebase-a-branch-in-memory.md)) writes commits again that the server can
already have: a normal push then fails.

## Decision

### The push
- The command is `git push --quiet origin <commit>:refs/heads/<branch>`: the hook `pre-push` and the SSH
  config of the user stay in use. No question, as for the fetch.
- It runs in the worktree that has the branch, if there is one: the hook tests the files of this branch.
- It sends a branch only to the branch of `origin` with the same name, as the mode `simple` of git. A
  branch made from `origin/main` can have it as its upstream: its commits must not go there by mistake.
- A branch with commits to pull is not pushed: the button pulls first ([0018](0018-pull-a-branch.md)).
- One fetch or push at a time for each project.

### The force push
- It is possible only when the branch had the last commit of its upstream, and lost it: the reflog of the
  branch has this commit. If not, the commits are from a different person or computer: pull first.
- The user confirms it. The dialog gives the number of the commits that `origin` loses and gets.
- `--force-with-lease=<branch>:<commit>` gives the commit that the user saw. The server refuses the push
  when its branch moved.
- The main branch never gets a force push: the default branch of `origin`, `main` and `master`.

## Other options
- `--force`: it replaces the commits that a colleague pushed after the last fetch.
- `--force-with-lease` without a commit: a fetch in the background makes it accept the unknown commits.
- `--force-if-includes`: it does the check of the reflog, but only when git runs, not before the click.
- Push to the upstream with a different name: possible later, with a confirmation.

## Consequences
- The app can now replace commits of `origin`. The notification gives the old commit.
- A clone has no reflog of the work done on a different computer: there, the app asks to pull first.
- A branch without an upstream has no arrow, so it has no push.
