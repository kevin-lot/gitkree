# 0072. The release updates the Homebrew cask
- Date: 2027-01-01
- Status: accepted

## Context
The cask is in its own repository, `kevin-lot/homebrew-tap`: see [0069](0069-release-for-each-commit.md). After each
release, a person wrote the version and the checksum of the zip there. Without this step, `brew upgrade` found nothing.

## Decision
- **The job `publish-homebrew-cask` of `release.yml` writes the cask**, after `create-release`. It runs
  `mise run local:publish-homebrew-cask`, which makes one commit in the tap.
- **The checksum is the one that GitHub calculated** for the zip of the public release: it is the file that Homebrew
  downloads.
- **A publication outside of GitHub asks first if its release is the newest one.** The cask and the dnf and apt
  repositories use the same action, `find-newest-release`: a run that starts again must not bring an old version back.
- **A failure of this job does not touch the release.** The cask keeps the old version, which still works. The job can
  run again: when the cask is up to date, it makes no commit.

## Other options
- The GitHub App of the other projects: it is made for more than this job needs.
- A schedule in the tap that looks for a new release: it needs no right, but the cask comes late, and a failure does not
  show in the release.
- A pull request in the tap: a person must merge it, for a change of two values.

## Consequences
- The cask keeps one line for the version and one line for the checksum: the task stops when it does not find them.
- A new place that publishes the release is a new job, with the same action.
