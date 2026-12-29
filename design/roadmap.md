# Roadmap

The next steps. A new kind of write in the repository needs a decision record first.

- **Tags of origin**: origin is the reference, for the fetch and for the deletion.
  - The app keeps the list of the tags of origin at the last fetch, and compares it at each fetch.
  - A tag that is new or moved on origin: the same change in local.
  - A tag that was on origin and is gone: deleted in local.
  - A tag that was never on origin: it stays, with a `↑`.
  - The app moves or deletes a local tag only if it is still on the commit of the list.
  - "delete tag", with the drag of a commit, deletes it in local and on origin: with only the local one deleted, the
    next fetch brings it back. If origin refuses, the local tag stays.
- **Release the app for macOS**, with Homebrew: `brew install --cask kevin-lot/tap/gitkree`.
  - No Apple account: the app is not notarized. The cask removes the quarantine, or Gatekeeper stops the app.
  - The cask is in its own repository, `kevin-lot/homebrew-tap`, with one file for each app. In this repository, each
    update of its version would be a commit on `main`, thus a new release.
  - Done: each release has the zip of `Gitkree.app`, for Apple Silicon only.
  - Next: each release writes the version and the checksum of the zip in the cask.
