# Packages and release

Each commit of `main` becomes a release: see [0069](decision/0069-release-for-each-commit.md). The workflows are in
`.github/workflows`, and the tasks in `mise-tasks/local`.

- GitHub writes the release notes from the titles of the pull requests: each title is a Conventional Commit that the
  user can understand.
- `RELEASE_VERSION` gives the version of a release. Without it, the version is `0.0.0`: no file contains the version.

## Build a package

```bash
mise run local:package rpm    # or deb: in a container, with podman. FEDORA=45 builds only this RPM
mise run local:test-install   # in a container: installs the package and examines it
mise run local:install        # installs the package built last (sudo)
```

A local package has the version `0.0.0`: `local:install` downgrades an installed release. The next `dnf upgrade` or
`apt upgrade` puts the release back.

winit and wgpu load Wayland, X11, xkbcommon and EGL when the app starts. The binary does not name these libraries, so
the packages recommend them.

## Build the app for macOS

```bash
mise run local:package-macos  # on a Mac with Apple Silicon: the zip of Gitkree.app
```

`local:test-install-macos` installs this zip and starts the app. It runs only in the CI, because it replaces the
installed app.

## Add a Fedora release

1. Change `FEDORA_RELEASES` in `mise.toml`.
2. Add its image, pinned by digest, to `fedora_image` in `packaging/container/build-image.sh`.
3. Add it to the matrices of `package-rpm` and of `test-install` in `.github/workflows/ci.yml`.
