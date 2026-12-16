# Packages and release

How to build the packages of gitkree, and how each commit of `main` becomes a release. The decision
[0002](decision/0002-release-for-each-commit.md) gives the reasons.

## Packages

```bash
mise run local:package rpm    # or deb: the packages, built in a container (dist)
mise run local:install        # install the package built last (sudo)
mise run local:test-install   # in a container: install the package as root and examine it
```

`mise run local:package` needs podman. On macOS: `brew install podman`, then `podman machine init`
and `podman machine start`. A volume keeps the Cargo downloads and the compiled crates. These
variables change the build:

| Variable | Effect |
|---|---|
| `FEDORA=45` | Builds the RPM of this Fedora release only. It must be in `FEDORA_RELEASES`. |
| `FEDORA_RELEASES` | The Fedora releases that get an RPM. It comes from `mise.toml`. |
| `PACKAGE_CACHE=dir` | Keeps the Cargo cache in `dir/deb` or `dir/rpm-<release>`, not in a volume. |

The package has the program, its menu entry, its icon and the license. The RPM is in
`packaging/rpm/gitkree.spec`, the deb in `[package.metadata.deb]` of `crates/gitkree/Cargo.toml`.

winit and wgpu load Wayland, X11, xkbcommon and EGL when the app starts. The binary does not name these
libraries, so the two packages recommend them.

## Repositories

`mise run local:sign-package-repos` signs the packages of `dist/`, and makes the website with the dnf
and apt repositories in `packaging/repo/`. `TEST_KEY=1` signs them with a key that it makes and
forgets.

## Version

The version is the highest release tag `v<major>.<minor>.<patch>` in the history. No file contains
it. `mise run local:version` shows it, and only this task calculates it.

- On the tag `v0.1.0`, a build has the version `0.1.0-1`.
- Three commits after the tag, a build has the version `0.1.0-1.3.gabc1234`.
- A local build with uncommitted changes also gets the time of the build:
  `0.1.0-1.3.gabc1234.dirty.202612131430`.
- The package build gives it to the compiler in `GITKREE_BUILD`, for `gitkree --version`.
  `local:test-install` makes sure that the program has the version of its package.

## CI and release

`ci.yml` checks each pull request. It also builds the packages, signs the repositories with a
temporary key, and installs the package from them on Debian and on each Fedora release.

`release.yml` runs for each commit of `main`: the tag, the same CI with the real key, the GitHub
release, then the repositories on GitHub Pages.

GitHub writes the release notes from the titles of the pull requests. Thus each title is a
Conventional Commit that the user can understand.

## Add a Fedora release

1. Change `FEDORA_RELEASES` in `mise.toml`.
2. Add its image, pinned by digest, to `fedora_image` in `packaging/container/build-image.sh`.
3. Add it to the matrices of `package` and of `test-install` in `.github/workflows/ci.yml`.
