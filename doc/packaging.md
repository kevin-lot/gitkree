# Packaging

Build a standalone package of gitree for macOS or Linux. gitree is one binary: it needs no OpenSSL
and no system libgit2.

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

It makes a `.app` and a `.dmg` on macOS. On Linux, it makes a `.deb`, an AppImage and the files of
a Pacman package.

- Make the package of each OS on that OS.
- The app is not signed: on another Mac, Gatekeeper shows a warning.
- The window needs Metal on macOS, and Vulkan or GL on Linux.
