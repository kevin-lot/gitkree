# Roadmap

The next steps. A new kind of write in the repository needs a decision record first.

- **Tags in sync with origin**: origin is the reference. The app keeps the list of the tags of origin at the last fetch,
  in its own data, and compares it at each fetch.
  - A tag that is new or moved on origin: the same change in local.
  - A tag that was on origin and is gone: deleted in local.
  - A tag that was never on origin: it stays, with a `↑`.
  - The app moves or deletes a local tag only if it is still on the commit of the list.
- **Delete tag** with the drag of a commit, always in local and on origin. If origin refuses, the local tag stays.
- **Release the app for macOS**, with Homebrew: `brew install --cask kevin-lot/tap/gitkree`.
  - No Apple account: the app is not notarized. The cask removes the quarantine, or Gatekeeper stops the app.
  - The cask is in its own repository, `kevin-lot/homebrew-tap`, with one file for each app. In this repository, each
    update of its version would be a commit on `main`, thus a new release.
  - The CI makes `Gitkree.app` on a macOS runner, installs it and starts it. Each release adds the zip, then writes its
    version and its checksum in the cask.
  - To choose first: Apple Silicon only, or Intel too.
