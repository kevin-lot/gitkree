# Roadmap

The next steps. The first three remove [limits](limits.md) of today.

1. Load the history progressively, past the maximum number of commits.
2. Give each branch a stable lane color, and keep the main branch on the left.
3. Watch the working folders of the worktrees, so that a file change or a deleted
   worktree refreshes the app.
4. Release the app for macOS: a CI job that makes the [package](architecture.md#packages), signed
   and notarized.
