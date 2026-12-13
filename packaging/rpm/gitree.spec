Name:           gitree
# Packages only: the tests are a step of their own (`mise run local:check`), and no debug packages.
%global debug_package %{nil}
# The version of the last release tag, given by `mise run local:package`.
Version:        %{gitree_version}
# 1 for a release; 1.<commits>.g<commit> for a later build, which sorts after the release it
# follows, so `dnf install` upgrades to it.
Release:        %{?gitree_release}%{!?gitree_release:1}%{?dist}
Summary:        Git history viewer for many projects, with a focus on worktrees
License:        MIT
Packager:       Gitree <mail+gitree@kevinlot.me>
URL:            https://github.com/kevin-lot/gitree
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
Gitree shows the git history of more than one project in one window, with their
worktrees. A colored column for each selected branch or worktree shows the commits
that it contains. It only reads the local repositories: it does not fetch or push.

%prep
%autosetup

%build
cargo build --locked --package gitree --release

%install
# `install -D` (create the parent folders) has no long form.
install -D --mode=0755 --preserve-timestamps --target-directory=%{buildroot}%{_bindir} \
  ${CARGO_TARGET_DIR:-target}/release/gitree
install -D --mode=0644 --preserve-timestamps \
  --target-directory=%{buildroot}%{_datadir}/applications crates/gitree/icons/gitree.desktop
install -D --mode=0644 --preserve-timestamps \
  --target-directory=%{buildroot}%{_datadir}/icons/hicolor/scalable/apps \
  crates/gitree/icons/gitree.svg

%files
%license LICENSE
%{_bindir}/gitree
%{_datadir}/applications/gitree.desktop
%{_datadir}/icons/hicolor/scalable/apps/gitree.svg

%changelog
* Sun Dec 13 2026 Gitree <mail+gitree@kevinlot.me> - 0.1.0-1
- First release: the changes of each version are in its GitHub release
