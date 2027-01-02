# Threads
- Status: applied

The UI thread never does git I/O. It sends requests to the worker, and shows the last snapshot that it
received.

- The worker is one thread. It does the other actions one after the other, then loads the project again.
- A work that can be long has a thread of its own, which sends its end to the worker: the network, a commit or
  a step of a conflict with its hooks, and the long reads (the commit of each line, the history of a file, the
  number of the lines, the colors of the code). The worker must not wait for them.
- A pull fetches in such a thread, then the worker moves the branch.
- A new long read stops the one before. libgit2 cannot stop the search of the commit of each line: one runs at
  a time, and only the last request waits.
- Each project has one [queue](../feature/remotes.md#queue) for the network (`network_queues.rs`). The read of
  the pull requests is not in it.
- The dialog of the system that chooses a folder is a future of `rfd`. The UI polls it at each frame, so the
  app needs no async runtime.

## The refresh

- The worker watches the common `.git` folder of each project, without the `.lock` files: a real change always
  comes with them. It waits for 300 ms without a message, then loads the project: one commit makes tens of
  events.
- A load that an action asks for starts after 300 ms at most, so continuous events cannot delay it. The worker
  answers the other requests during this wait.
- Nothing watches the files of the worktrees. The worker reads the ones of the open project
  [at an interval](../feature/commit.md#refresh), when the window has the focus.

## The snapshot

The UI does not change a snapshot: the worker sends a new one, and the old one stays on the screen until then.
It is in an `Rc`, so a panel has its own reference during its frame. Not a snapshot that leaves the list
during the frame: a new `return` can lose the project.
