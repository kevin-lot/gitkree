# Packaging

gitree builds as one binary that needs no system libraries:

- `git2` compiles libgit2 (`vendored-libgit2`) without https and ssh, so there is no OpenSSL.
- wgpu draws the window: Metal on macOS, Vulkan or GL on Linux.

## Build dependencies

- Linux (Fedora): a C compiler (`gcc`) for libgit2. The app loads Wayland, X11 and xkbcommon
  when it starts. Each desktop has them.
- macOS: `xcode-select --install`.

## Make a package

```bash
cargo install cargo-packager --locked
cd crates/gitree
cargo packager --release
```

It makes a `.app` and a `.dmg` on macOS, and a `.deb` and an AppImage on Linux. The
configuration is in `[package.metadata.packager]` of `crates/gitree/Cargo.toml`.

- Make the package of each OS on that OS, or in a CI matrix with macOS and Linux.
- Add the icons (`icons = [...]`) before a release.
- On macOS, sign and notarize the app, or Gatekeeper shows a warning.
