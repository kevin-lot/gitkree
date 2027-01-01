# Install

How to install gitkree from its packages, or from its sources.

## Fedora

For Fedora 45:

```bash
sudo dnf config-manager addrepo --from-repofile=https://kevin-lot.github.io/gitkree/gitkree.repo
sudo dnf install gitkree
```

If dnf does not know `config-manager`, install `dnf5-plugins` first.

## Debian and Ubuntu

For Debian 13, Ubuntu 24.04 and later:

```bash
sudo curl --fail --location --output /etc/apt/sources.list.d/gitkree.sources --show-error --silent https://kevin-lot.github.io/gitkree/gitkree.sources
sudo apt update
sudo apt install gitkree
```

## macOS

For a Mac with Apple Silicon, with [Homebrew](https://brew.sh):

```bash
brew install --cask kevin-lot/tap/gitkree
```

If Homebrew asks you to trust the tap, run `brew trust kevin-lot/tap` first. The app has no signature from Apple: the
cask removes the quarantine, or macOS refuses to open it.

## New versions

`dnf upgrade`, `apt upgrade` and `brew upgrade` install the new versions. The changes of each version are in its
[GitHub release](https://github.com/kevin-lot/gitkree/releases). To see the installed version, use
`gitkree --version`.

## The signing key

The packages and the repositories are signed. The [website](https://kevin-lot.github.io/gitkree/)
shows the fingerprint of the key. When dnf asks you to import the key, make sure that it shows this
fingerprint. With apt, the key is in the `.sources` file. To see its fingerprint:

```bash
curl --fail --location --show-error --silent https://kevin-lot.github.io/gitkree/gitkree.asc | gpg --show-keys
```

## From the sources

You need a C compiler (`gcc` on Linux, `xcode-select --install` on macOS) and the Rust of
`mise.toml` ([mise](https://mise.jdx.dev) installs it: `mise install`). gitkree is one binary: it
needs no OpenSSL and no system libgit2.

```bash
cargo install --locked --path crates/gitkree
```

This installs only the program: the app menu has no entry. `gitkree --version` gives `0.0.0`.

On a Mac with Apple Silicon, to make `Gitkree.app` in `target/macos`:

```bash
mise run local:package macos
```

The app has no signature from Apple: on another Mac, Gatekeeper stops it.

## Graphics

The window needs Vulkan or GL on Linux, and Metal on macOS.
