Name:           gitkree
# Packages only: the tests are a step of their own (`mise run local:check`), and no debug packages.
%global debug_package %{nil}
# The version of the release, or 0.0.0 outside a release, given by `mise run local:package`.
Version:        %{gitkree_version}
# 1 for a release; 1.<commits>.g<commit> for a build outside a release. Its version 0.0.0 sorts
# before each release: `mise run local:install` downgrades an installed release.
Release:        %{?gitkree_release}%{!?gitkree_release:1}%{?dist}
Summary:        Git history viewer for many projects, with a focus on worktrees
License:        MIT AND OFL-1.1
Packager:       Gitkree <mail+gitkree@kevinlot.me>
URL:            https://github.com/kevin-lot/gitkree
Source0:        %{name}-%{version}.tar.gz

# Rust (cargo, rustc) comes from mise.toml, installed in the build image by `mise run local:package`.
BuildRequires:  gcc
# The app loads these libraries when it starts: the binary does not name them.
Recommends:     libglvnd-egl
Recommends:     libwayland-client
Recommends:     libwayland-egl
Recommends:     libX11
Recommends:     libX11-xcb
Recommends:     libXcursor
Recommends:     libXi
Recommends:     libxkbcommon
Recommends:     libxkbcommon-x11
# Opens the folder of a project or of a worktree.
Recommends:     xdg-utils

%description
Gitkree shows the git history of more than one project in one window, with their
worktrees. The graph has a color for each selected branch or worktree. It stages
and commits files, moves branches with a drag, and works with the remotes.

%prep
%autosetup

%build
cargo build --locked --package gitkree --release

%install
# `install -D` (create the parent folders) has no long form.
install -D --mode=0755 --preserve-timestamps --target-directory=%{buildroot}%{_bindir} \
  ${CARGO_TARGET_DIR:-target}/release/gitkree
install -D --mode=0644 --preserve-timestamps \
  --target-directory=%{buildroot}%{_datadir}/applications \
  crates/gitkree/icons/me.kevinlot.gitkree.desktop
install -D --mode=0644 --preserve-timestamps \
  --target-directory=%{buildroot}%{_datadir}/icons/hicolor/scalable/apps \
  crates/gitkree/icons/gitkree.svg

%files
%license LICENSE crates/gitkree/fonts/Inter-LICENSE.txt crates/gitkree/grammars/LICENSES.md
%{_bindir}/gitkree
%{_datadir}/applications/me.kevinlot.gitkree.desktop
%{_datadir}/icons/hicolor/scalable/apps/gitkree.svg

%changelog
* Sun Dec 13 2026 Gitkree <mail+gitkree@kevinlot.me> - 0.1.0-1
- First release: the changes of each version are in its GitHub release
