# Roadmap

The next steps. A new kind of write in the repository needs a decision record first.

- **Release the app for macOS**, with Homebrew: `brew install --cask kevin-lot/tap/gitkree`.
  - No Apple account: the app is not notarized. The cask removes the quarantine, or Gatekeeper stops the app.
  - The cask is in its own repository, `kevin-lot/homebrew-tap`, with one file for each app. In this repository, each
    update of its version would be a commit on `main`, thus a new release.
  - Done: each release has the zip of `Gitkree.app`, for Apple Silicon only.
  - Next: each release writes the version and the checksum of the zip in the cask.
- **Stage a part of a file**: one block of changes, and not the full file. Today, a click stages the full file.
