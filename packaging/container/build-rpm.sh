#!/usr/bin/env bash
# Runs in the image of build-rpm.containerfile: builds the RPM from the tarball
# in /packaging/sources, into /dist. GITREE_BUILD is the version: <version>-<release>.
set -o errexit -o nounset -o pipefail

version=${GITREE_BUILD%%-*}
release=${GITREE_BUILD#*-}

mkdir --parents ~/rpmbuild/SOURCES
cp "/packaging/sources/gitree-$version.tar.gz" ~/rpmbuild/SOURCES/
# `rpmbuild -bb` (build the binary packages) has no long form.
rpmbuild -bb --define "gitree_release $release" --define "gitree_version $version" \
  /packaging/rpm/gitree.spec
cp ~/rpmbuild/RPMS/*/*.rpm /dist/
