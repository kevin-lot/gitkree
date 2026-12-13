# Install

How to install gitree from its packages (Linux) or from its sources (Linux and macOS).

## Fedora

For the Fedora releases that Fedora supports:

```bash
sudo dnf config-manager addrepo --from-repofile=https://kevin-lot.github.io/gitree/gitree.repo
sudo dnf install gitree
```

If dnf does not know `config-manager`, install `dnf5-plugins` first.

## Debian and Ubuntu

For Debian 13, Ubuntu 24.04 and later:

```bash
sudo curl --fail --location --output /etc/apt/sources.list.d/gitree.sources --show-error --silent https://kevin-lot.github.io/gitree/gitree.sources
sudo apt update
sudo apt install gitree
```

## New versions

`dnf upgrade` and `apt upgrade` install the new versions. The changes of each version are in its
[GitHub release](https://github.com/kevin-lot/gitree/releases). To see the installed version, use
`gitree --version`.

## The signing key

The packages and the repositories are signed. The [website](https://kevin-lot.github.io/gitree/)
shows the fingerprint of the key. When dnf asks you to import the key, make sure that it shows this
fingerprint. With apt, the key is in the `.sources` file. To see its fingerprint:

```bash
curl --fail --location --show-error --silent https://kevin-lot.github.io/gitree/gitree.asc | gpg --show-keys
```

## From the sources

You need a C compiler (`gcc` on Linux, `xcode-select --install` on macOS) and the Rust of
`mise.toml` ([mise](https://mise.jdx.dev) installs it: `mise install`). gitree is one binary: it
needs no OpenSSL and no system libgit2.

```bash
cargo install --locked --path crates/gitree
```

This installs only the program: the app menu has no entry. `gitree --version` gives `0.0.0`.

On macOS, to make a `.app` and a `.dmg`:

```bash
cargo install cargo-packager --locked
cd crates/gitree
cargo packager --release
```

The app is not signed: on another Mac, Gatekeeper shows a warning.

## Graphics

The window needs Vulkan or GL on Linux, and Metal on macOS.
