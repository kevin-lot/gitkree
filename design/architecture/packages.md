# Packages
- Status: applied

[The release](release.md) has one RPM for each Fedora release of `FEDORA_RELEASES` in `mise.toml`, one deb,
and a zip of the app for macOS. Linux and macOS have the same functions, in `lib/linux.sh` and `lib/macos.sh`
for the tasks, and in `package-…` and `test-install-…` of `.github/actions` for the release. A change of one
can need the same change of the other.

- `FEDORA_RELEASES` has only the Fedora of the user. Not one RPM for all the Fedora releases: it needs the
  oldest glibc of them, and dnf has one repository for each release.
- Not `cargo-packager`: it makes no RPM, and the CI must compile it.
- Not an AppImage: the system checks no signature of it, and does not upgrade it.
- winit and wgpu load Wayland, X11, xkbcommon and EGL when the app starts. The binary does not name these
  libraries, so the packages recommend them.

## The app for macOS

- The zip is for Apple Silicon only, as the Mac of the user.
- There is no Apple account: it has a price each year, for one user. The app has a local signature, which
  Apple Silicon needs to start a program, and Apple does not examine it: see
  [the install](../../doc/install.md#macos). This signature changes with each version, so macOS can ask again
  for the access to a folder such as Documents.
- `local:package macos` uses only the tools of macOS and Cargo.
- The release installs the zip on a Mac and starts the app.

## Build a package

```bash
mise run local:package rpm    # or deb: in a container, with podman
mise run local:test-install   # in a container: installs the package and examines it
mise run local:install        # installs the package built last (sudo)
mise run local:package macos  # on a Mac with Apple Silicon: the zip of Gitkree.app
```

- A package built on a computer has the version `0.0.0`: `local:install` downgrades an installed release. The
  next `dnf upgrade` or `apt upgrade` puts the release back.
- On a Mac, `local:test-install` runs only in the CI, because it replaces the installed app.
