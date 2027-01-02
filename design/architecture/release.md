# Release
- Status: applied

Each commit of `main` is a release, also when it changes only the docs: one rule with no exception. So each
merge is public some minutes later, and dnf, apt and Homebrew upgrade gitkree with the other programs.
`release.yml` does all the steps, because a tag made by a workflow starts no other workflow.

- The CI of a pull request makes no package: the pull request would wait for them, and for a free Mac. So an
  error of a package, or of the build on macOS, shows only after the merge. Nothing is public then: merge a
  fix. To examine a change of a package before the merge, [build it](packages.md#build-a-package) on a
  computer.
- The packages start after the tests: an app that fails its tests needs no package.
- The jobs that test the install use the same repositories that the release publishes.
- A release needs all the packages and their install tests. Not Linux without macOS when GitHub has no free
  Mac: the versions would be different.
- GitHub cancels a job that gets no Mac in 15 minutes. `retry-release.yml` then runs the failed jobs again, up
  to 8 attempts, about 2 hours. It does nothing when a job has a real error.
- The releases are in a queue: two close merges give two releases, in their order.
- A tag can have no release, when a check fails. Run the failed jobs again, or merge a fix: the next commit
  gets a new tag.
- The tasks in `mise-tasks/generated/` are copies that Hardening writes: change them in Hardening.

## The version

- It comes from the Conventional Commits since the last release tag: the title of the pull request, and the
  commits in the body of its squash commit. Use the type that the change has. GitHub writes the release notes
  from the titles, so the user must understand them.
- Only `create-tag` chooses the version. The workflow gives it to the tasks in `RELEASE_VERSION`: no task
  looks for the tag again, and no file holds the version of a release. Without it, the version is `0.0.0`.

## The places that publish the release

The dnf and apt repositories are on GitHub Pages, and the cask is in its own repository,
`kevin-lot/homebrew-tap`. Not in this one: each update of the cask would be a commit on `main`, thus a new
release.

- A publication outside of the GitHub release first asks `find-newest-release`: a run that starts again must
  not bring an old version back. A new place is a new job, with the same action.
- `publish-homebrew-cask` writes the version and the checksum of the zip in the cask, in one commit. The
  checksum is the one that GitHub calculated for the public zip: it is the file that Homebrew downloads.
- The cask keeps one line for each of the two: the task stops when it does not find them.
- A failure of this job does not touch the release: the cask keeps the old version, which still works. The job
  can run again: when the cask is up to date, it makes no commit.
- Not a schedule in the tap that looks for a new release: the cask comes late, and a failure does not show in
  the release. Not a pull request in the tap: a person must merge it, for a change of two values.
- Not a cask with `version :latest`: `brew upgrade` skips it.
