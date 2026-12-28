# 0069. Each commit of `main` is a release
- Date: 2026-12-27
- Status: accepted

## Context
gitkree had no version and no release. `mise run install` compiled the app on the computer, and
wrote its menu entry in the home folder.

- A new version needed the sources, Rust and a build.
- The user also has a Mac, and wants the same upgrades there.
- The other projects of the user release each commit of `main`, with the same tasks of Hardening.

## Decision

### The release
`.github/workflows/release.yml` runs on a push to `main`. Its jobs run in this sequence:

1. `create-tag` runs `mise run generated:hardening:create-tag`. The version comes from the
   Conventional Commits since the last release tag: `feat` gives a minor version, a breaking change
   (`!`) a major version, all the others a patch.
2. `ci` runs the checks of a pull request on this commit: `audit` and `check`. Only `check` runs the
   tests: no package starts before them.
3. `package-deb`, `package-rpm` and `package-macos` make the packages, with no cache.
4. `sign-package-repos` signs the repositories of the deb and the RPM.
5. `test-install-deb`, `test-install-rpm` and `test-install-macos` install the packages.
6. `create-release` runs `mise run generated:hardening:create-release` with the tag of `create-tag`:
   one GitHub release, with the packages.
7. `publish-package-repos` publishes the repositories of this run on GitHub Pages, unless a newer
   release exists: a run that starts again must not bring old packages back.

The workflow has a queue (`queue: max`): two close merges give two releases, in their order. Without
the key, the release stops at `sign-package-repos`, and nothing is public.

### The packages
One signed RPM for Fedora 45, the release of the user, and one deb. They come from dnf and apt
repositories, so the system upgrades gitkree with the other programs. The packages replace
`mise run install`.

### The app for macOS
The release has a zip of `Gitkree.app`, for Apple Silicon only. A Homebrew cask will install it, from the repository
`kevin-lot/homebrew-tap`: `brew upgrade` then upgrades gitkree with the other programs.

- There is no Apple account: the app has a local signature, which Apple Silicon needs to start a program, and Apple does
  not examine it. The cask removes the quarantine, or Gatekeeper stops the app.
- `local:package macos` uses only the tools of macOS: `iconutil`, `plutil`, `codesign` and `ditto`.
- The CI installs the zip on a Mac, and starts the app.

### One version for Linux and macOS
A release needs all the packages and their install tests. If GitHub has no free Mac, nothing is public: run the failed
job again.

### The version
Only `create-tag` chooses the version. The release gives it to the tasks in `RELEASE_VERSION`: no task
looks for the tag again, and no file holds the version. `gitkree --version` shows it.

### A pull request makes no package
The CI of a pull request runs only `audit` and `check`. The packages took 12 minutes on Linux, and GitHub often had no
free Mac: the pull request then failed after 15 minutes. `local:package` makes a package on a computer.

## Other options
- The packages of `cargo-packager` on Linux: it makes no RPM.
- One RPM for all the Fedora releases: it needs the oldest glibc of them, and dnf has one repository
  for each release.
- An RPM for each release that Fedora supports: the only user has one release.
- The packages at the same time as the tests: the CI is faster, but it makes packages of an app that fails its tests.
- The packages in each pull request too: a pull request waits for them and for a free Mac.
- The release of Linux without macOS when GitHub has no free Mac: the versions would be different.
- An AppImage: no signature that the system checks, and no automatic upgrade.
- An Apple account: 99 $ each year, for one user.
- `cargo-packager` for the app: its last version is one year old, and the CI must compile it.
- The cask in this repository: each update of its version is a commit on `main`, thus a new release.
- A cask with `version :latest`: `brew upgrade` skips it.
- An app for Intel too: the Mac of the user has Apple Silicon.
- A release only for `feat` and `fix`. The user wants one rule with no exception.

## Consequences
- Each merge is public some minutes later, also when it changes only the docs.
- The title of a pull request, and the commits in the body of its squash commit, give the version:
  use the type that the change has.
- A tag can have no release, when a check fails. Run the failed jobs again, or merge a fix: the next
  commit gets a new tag.
- The local signature changes with each version: macOS can ask again for the access to a folder such as Documents.
- A change that breaks a package, or the build on macOS, shows only after the merge. Nothing is public then: merge a
  fix.
- The release gives `RELEASE_VERSION` to `local:package`, through `local:version`, and to
  `local:sign-package-repos`, for the docs ref of the website. A package without it has the
  version `0.0.0`: a package built on a computer. A build from the sources
  with Cargo always gives `0.0.0`.
- The tasks of the project are in `mise-tasks/local/`. The tasks in `mise-tasks/generated/` are
  copies that Hardening writes: change them in Hardening.
