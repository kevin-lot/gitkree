# 0033. Skip the commits of a squash merge
- Date: 2026-12-23
- Status: accepted

## Context
A squash merge writes the commits of a branch as one commit, with an other id. git does not see that the work is
there: a rebase of the branch writes the same changes again, and has a conflict with them. A branch that starts from a
merged branch has the same problem. The deletion of the branch also tells that its commits are lost.

In the history of gitkree, `git rebase` fails on 46 of the 70 branches after their squash merge.

## Decision
`squash.rs` finds the first commits of a branch whose changes the other branch already has:

- It reads each commit that only the other branch has, the oldest first.
- It does the squash merge again in memory, on the parent of this commit: first with all the commits of the branch, then
  with one less each time. The same files as in the commit prove that the commits are in it.
- After a match, it continues with the other commits of the branch: a pile of branches has more than one squash merge.
- A commit that changes a file that the branch does not change is not tested. The branch must also have no file that
  nobody else changed. This makes the search fast.

The rebase leaves these commits out, and the dialog shows them before the click. The deletion does not count them as
lost.

## Other options
- `git patch-id`: it compares the text of the changes. It misses the branch when the other branch changed a line near
  them before the merge.
- The data of the pull request on GitHub: it needs a token and the network, and works for one host only.
- `git rebase --onto` by hand: the user must find the last merged commit.

## Consequences
- The equivalent command is `git rebase --onto <onto> <last skipped commit> <branch>`.
- A squash that the user changed during the merge, or a commit that has more than one branch, is not always found. The
  rebase is then as before: a conflict changes nothing.
- A branch with a merge commit is found only when all of it is there. It then moves forward: gitkree does not write a merge
  commit again.
- When the other branch reverted the squash merge, the commits are not skipped: their changes are not there any more. A new
  squash merge of the same commits counts.
- The search writes nothing in the repository: its merges are in memory.
- In a partial clone, a file that is not on the computer stops the search. The rebase and the deletion
  are then as before.
- The deletion of a branch of a remote does not use it.
