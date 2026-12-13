#!/usr/bin/env bash
# Runs in the image of build-deb.containerfile: builds the deb package from the tarball
# in /packaging/sources, into /dist. GITKREE_BUILD is the version: <version>-<release>.
set -o errexit -o nounset -o pipefail

version=${GITKREE_BUILD%%-*}

mkdir --parents /build
tar --directory /build --extract --file "/packaging/sources/gitkree-$version.tar.gz" --gzip \
  --strip-components=1
cd /build

cargo deb --deb-version "$GITKREE_BUILD" --locked --output /dist/ --package gitkree
