#!/usr/bin/env bash
# Runs in the image of build-rpm.containerfile: builds the RPM from the tarball
# in /packaging/sources, into /dist. GITKREE_BUILD is the version: <version>-<release>.
set -o errexit -o nounset -o pipefail

version=${GITKREE_BUILD%%-*}
release=${GITKREE_BUILD#*-}

mkdir --parents ~/rpmbuild/SOURCES
cp "/packaging/sources/gitkree-$version.tar.gz" ~/rpmbuild/SOURCES/
# `rpmbuild -bb` (build the binary packages) has no long form.
rpmbuild -bb --define "gitkree_release $release" --define "gitkree_version $version" \
  /packaging/rpm/gitkree.spec
cp ~/rpmbuild/RPMS/*/*.rpm /dist/
