# shellcheck shell=bash
# The deb and rpm packages: `build_package` and `test_install`, as in macos.sh.
# The packages come from containers (packaging/container). Their images and a Cargo volume stay, so
# the next build is fast.

# Gives `build_image`, `$debian_image` and `$fedora_image`.
# shellcheck source=packaging/container/build-image.sh
source packaging/container/build-image.sh

# Set in the CI: then the install runs outside a container too.
ci=${CI:-}
# `check` sets it to 1: all the checks run, then the task fails.
failed=0
# The Fedora releases that get an RPM, from mise.toml.
fedora_releases=${FEDORA_RELEASES:?}
# FROM_REPO=1: install from the repositories of `mise run local:sign-package-repos`, as
# `dnf upgrade` does.
from_repo=${FROM_REPO:-}
# The files of the release.
out_path=dist
# PACKAGE_CACHE=<folder>: keep the Cargo caches in this folder, not in volumes.
package_cache_path=${PACKAGE_CACHE:-}
repo_path=$PWD/packaging/repo
# The sources of the build, which the containers read.
sources_path=packaging/sources

# Adds the repository files of packaging/repo (FROM_REPO=1), with local addresses.
add_repositories() {
  local format=$1
  if [[ -z $from_repo ]]; then
    return
  fi
  if [[ $format == rpm ]]; then
    local_repository_file gitkree.repo >/etc/yum.repos.d/gitkree.repo
    return
  fi
  local_repository_file gitkree.sources >/etc/apt/sources.list.d/gitkree.sources
}

# Builds the deb package with the version <build>.
build_deb() {
  local build=$1 image rust
  rust=$(rust_version)
  rm --force "$out_path"/*.deb
  image=$(build_image build-deb BASE="$debian_image" RUST="$rust")
  build_in deb "$image" build-deb.sh "$build"
}

# Runs packaging/container/<script> in <image>, with the Cargo cache <cache> and the version <build>.
build_in() {
  local build=$4 cache=$1 image=$2 script=$3 volume
  volume=$(cargo_cache "$cache")
  podman run --env CARGO_HOME=/cache/cargo --env CARGO_TARGET_DIR=/cache/target \
    --env GITKREE_BUILD="$build" --rm --volume "$volume:/cache:Z" \
    --volume "$PWD/$out_path:/dist:Z" --volume "$PWD/packaging:/packaging:Z" "$image" \
    bash "/packaging/container/$script"
}

# Builds the package of the format <format>, deb or rpm, with the version <build>.
build_package() {
  local build=$2 format=$1
  pack_sources "$build"
  "build_$format" "$build"
}

# Builds one RPM with the version <build> for each Fedora release: each links to the libraries of
# its release.
build_rpm() {
  local base build=$1 image release rust
  rust=$(rust_version)
  rm --force "$out_path"/*.rpm
  for release in $fedora_releases; do
    base=${fedora_image[$release]:-}
    if [[ -z "$base" ]]; then
      echo "No pinned image for Fedora $release: add it to packaging/container/build-image.sh" >&2
      exit 1
    fi
    image=$(build_image build-rpm BASE="$base" RUST="$rust")
    build_in "rpm-$release" "$image" build-rpm.sh "$build"
  done
}

# Prints the Cargo cache <name>: a folder of PACKAGE_CACHE, else a volume.
cargo_cache() {
  local cache_path name=$1
  if [[ -z $package_cache_path ]]; then
    echo "gitkree-build-$name"
    return
  fi
  cache_path="$package_cache_path/$name"
  mkdir --parents "$cache_path"
  realpath "$cache_path"
}

# Runs the command after <what>, then prints "ok" or "FAILED" with <what>.
check() {
  local what=$1
  shift
  if "$@"; then
    echo "ok: $what"
    return
  fi
  echo "FAILED: $what" >&2
  failed=1
}

# Checks the installed files: version, libraries, menu entry, icon.
check_install() {
  local format=$1 package program
  package=$(package_version "$format")
  program=$(gitkree --version | cut --delimiter=' ' --fields=2)
  check "gitkree $program, from the package $package" same_version "$package" "$program"
  if [[ $format == rpm ]]; then
    check "the RPM of this Fedora release" for_this_fedora "$package"
  fi
  check "libraries of gitkree" libraries_found /usr/bin/gitkree
  check "menu entry" desktop-file-validate /usr/share/applications/me.kevinlot.gitkree.desktop
  # `test` has no long options.
  # options-check: keep
  check "icon" test -s /usr/share/icons/hicolor/scalable/apps/gitkree.svg
}

# Whether <package> is built for this Fedora release: it ends with `.fc45` on Fedora 45.
# shellcheck disable=SC2329 # called through check
for_this_fedora() {
  local package=$1
  [[ $package == *".fc$(rpm --eval '%{fedora}')" ]]
}

# Installs the checking tool and the package, with its dependencies, as a user gets them.
install_packages() {
  local format=$1 install packages
  install=(env DEBIAN_FRONTEND=noninteractive apt-get --quiet=2 install --yes)
  if [[ $format == rpm ]]; then
    install=(dnf --assumeyes --quiet install)
  fi
  if [[ $format == deb ]]; then
    apt-get --quiet=2 update
  fi
  mapfile -t packages < <(package_files "$format")
  if ((${#packages[@]} != 1)); then
    echo "Expected 1 package in $out_path, found ${#packages[@]}: mise run local:package $format" >&2
    exit 1
  fi
  "${install[@]}" desktop-file-utils "${packages[@]}" >/dev/null
}

# Whether all the libraries of <program> are found.
# shellcheck disable=SC2329 # called through check
libraries_found() {
  local program=$1
  ! grep --quiet "not found" <<<"$(ldd "$program")"
}

# Prints the repository file <name> of packaging/repo, with file:// addresses to this folder.
local_repository_file() {
  local name=$1
  # baseurl=https://…/rpm/$releasever becomes baseurl=file://<repo>/rpm/$releasever.
  sed --regexp-extended \
    "s#^(baseurl|gpgkey|URIs)(=|: )https?://[^ ]*/(rpm/[^ ]*|deb/|gitkree.asc)\$#\\1\\2file://$repo_path/\\3#" \
    "$repo_path/$name"
}

# Packs the working tree, committed or not, without the build outputs: the sources of the build.
pack_sources() {
  local build=$1 version
  version=${build%%-*}
  echo "Building $build" >&2
  # The tarballs of other versions go first.
  rm --force --recursive "$sources_path"
  mkdir --parents "$out_path" "$sources_path"
  tar --create --exclude=./.package-cache --exclude=./dist --exclude=./packaging/repo \
    --exclude="./$sources_path" --exclude=./target --exclude=.git \
    --file "$sources_path/gitkree-$version.tar.gz" --gzip \
    --transform "s,^\.,gitkree-$version," .
}

# Prints the package to install: the file of dist for this system, or its name (FROM_REPO=1).
package_files() {
  local format=$1 name='*.deb'
  if [[ -n $from_repo ]]; then
    echo gitkree
    return
  fi
  # dist has one RPM for each Fedora release.
  if [[ $format == rpm ]]; then
    name="*.fc$(rpm --eval '%{fedora}').*.rpm"
  fi
  find "$(realpath "$out_path")" -maxdepth 1 -name "$name" | sort
}

# Prints the package format of this system: rpm when dnf is there, else deb.
package_format() {
  if [[ -x /usr/bin/dnf ]]; then
    echo rpm
    return
  fi
  echo deb
}

# Prints the version of the installed package: <version>-<release>.
package_version() {
  local format=$1
  if [[ $format == rpm ]]; then
    rpm --query --queryformat='%{VERSION}-%{RELEASE}' gitkree
    return
  fi
  dpkg-query --show --showformat='${Version}' gitkree
}

# Stops unless this runs in a container or in the CI.
require_container() {
  if [[ -e /run/.containerenv || -e /.dockerenv || -n $ci ]]; then
    return
  fi
  echo "This installs packages as root: run it in a container or the CI" >&2
  exit 1
}

# Prints the Rust version of mise.toml. A new version makes new images.
rust_version() {
  mise config get --file mise.toml tools.rust.version
}

# Whether the program has the version of its package, <version>-<release>.
# The RPM adds the distribution after a dot: `.fc45`. A prefix alone would accept 1-1 for 1-10.
# shellcheck disable=SC2329 # called through check
same_version() {
  local package=$1 program=$2
  [[ -n $program && $program != 0.0.0 && ($package == "$program" || $package == "$program."*) ]]
}

# Installs the package built last as root, and checks it.
test_install() {
  local format
  require_container
  format=$(package_format)
  add_repositories "$format"
  install_packages "$format"
  check_install "$format"
  exit "$failed"
}
