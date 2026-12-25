# Roadmap

The next steps. A new kind of write in the repository needs a decision record first.

- **Conflicts of a rebase and of a stash**: today the app refuses them. The user can start the action anyway, resolve
  the files in their IDE, and finish in the app: resolved, continue, abort. The app has no editor of conflicts, and does
  not open the IDE.
- **Tags in sync with origin**: origin is the reference. The app keeps the list of the tags of origin at the last fetch,
  in its own data, and compares it at each fetch.
  - A tag that is new or moved on origin: the same change in local.
  - A tag that was on origin and is gone: deleted in local.
  - A tag that was never on origin: it stays, with a `↑`.
  - The app moves or deletes a local tag only if it is still on the commit of the list.
- **Delete tag** with the drag of a commit, always in local and on origin. If origin refuses, the local tag stays.
- **Find a deleted worktree** without a change in the `.git` folder ([limits](limits.md)).
- **Release the app for macOS**: a CI job that makes the `.app` with `cargo-packager`, signed and notarized. Without
  this, Gatekeeper shows a warning.
- **Search with Ctrl+F** in the history.
