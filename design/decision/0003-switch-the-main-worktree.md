# 0003. The app switches the branch of the main worktree
- Date: 2026-12-15
- Status: accepted

## Context
[0001](0001-rust-egui-libgit2.md) made gitkree an app that only reads the repositories. To test or
read a branch, the user had to leave the app and run `git switch` in a terminal.

## Decision

### The write
A double-click on a branch, in the sidebar or on its label in the graph, switches the main worktree
to this branch. It is the only write of the app. It changes no other worktree: a worktree keeps the
branch that it was made for.

### The switch
`gitkree-core/src/checkout.rs` does what `git switch` does, with `git2` and without a `git`
process:

1. A remote branch gives the local branch with the same name. When this branch does not exist, the
   switch creates it, with the remote branch as its upstream.
2. `checkout_tree` in safe mode puts the files of the branch in the worktree. It refuses to change a
   file that has a change that is not committed.
3. `set_head` puts HEAD on the branch.

The worker does the switch, then loads the project again.

### The refusals
Nothing changes when the switch is refused:

- Another worktree has the branch: git allows a branch in one worktree only. As git, the app reads
  the HEAD of the worktree in the `.git` folder: a worktree whose folder is missing keeps its branch
  until `git worktree prune`. The app selects this worktree.
- The switch would lose a change that is not committed.
- A merge, a rebase, a cherry-pick, a revert, a bisect or `git am` is not finished.
- The repository has a sparse checkout, or a `.gitattributes` (of HEAD, of the branch, or
  `info/attributes`, or the global attributes file) gives a file a filter whose driver is in the config, such as Git LFS: libgit2
  would write all the files, or the files without their filter. A driver alone, as
  `git lfs install` writes it in the global config, does not stop the switch.

## Other options
- Run `git switch`: it needs git on the system, and the app must parse its messages.
- Switch any worktree, with a menu: no real need, and a worktree stays on its branch until it is
  removed.
- A stash before the switch: it hides the changes of the user. git does not do it either.

## Consequences
- The app writes to a repository only through `checkout::switch`. A new write needs a new decision.
- A write runs on the worker, as the reads do.
- The switch does not run the git hooks (`post-checkout`), and does not update the submodules, as
  `git switch` without `--recurse-submodules`.
