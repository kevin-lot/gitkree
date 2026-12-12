# Roadmap

The next steps. The first four remove [limits](limits.md) of today.

1. Load the history progressively, past the maximum number of commits.
2. Give each branch a stable lane color, and keep the main branch on the left.
3. Watch the working folders of the worktrees, so that a file change refreshes the app.
4. Open the dialog "Add repository…" without blocking the UI (`rfd` async).
5. Add the app icons to the [packages](architecture.md#packages) (`icons = [...]`), before a
   release. Then add CI jobs that package, in a matrix with macOS and Linux.
