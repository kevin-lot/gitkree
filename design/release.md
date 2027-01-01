# Packages and release

Each commit of `main` becomes a release: see [0069](decision/0069-release-for-each-commit.md). The workflows are in
`.github/workflows`, and the tasks in `mise-tasks/local`.

- A pull request makes no package: only the release does. To examine a change of a package before the merge, build it
  on a computer.
- GitHub writes the release notes from the titles of the pull requests: each title is a Conventional Commit that the
  user can understand.
- Linux and macOS have the same files, with the same functions: `lib/linux.sh` and `lib/macos.sh` for the tasks,
  `package-…` and `test-install-…` in `.github/actions` for the release. A change of one can need the same change of the
  other.
- GitHub cancels a job that gets no Mac in 15 minutes. `retry-release.yml` then runs the failed jobs of the release
  again, up to 8 attempts, about 2 hours. It does nothing when a job has a real error.
- The release writes its version in the Homebrew cask, in `kevin-lot/homebrew-tap`: see
  [0072](decision/0072-the-release-updates-the-homebrew-cask.md).
- `RELEASE_VERSION` gives the version of a release. Without it, the version is `0.0.0`: no file contains the version.

## Build a package

```bash
mise run local:package rpm    # or deb: in a container, with podman
mise run local:test-install   # in a container: installs the package and examines it
mise run local:install        # installs the package built last (sudo)
```

A local package has the version `0.0.0`: `local:install` downgrades an installed release. The next `dnf upgrade` or
`apt upgrade` puts the release back.

winit and wgpu load Wayland, X11, xkbcommon and EGL when the app starts. The binary does not name these libraries, so
the packages recommend them.

## Build the app for macOS

```bash
mise run local:package macos  # on a Mac with Apple Silicon: the zip of Gitkree.app
```

On a Mac, `local:test-install` installs this zip and starts the app. It runs only in the release, because it
replaces the installed app.
