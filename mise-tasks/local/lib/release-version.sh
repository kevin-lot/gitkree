# shellcheck shell=bash
# mise-tasks/local/version, mise-tasks/local/sign-package-repos and mise-tasks/local/test-version
# load this file. RELEASE_VERSION comes from create-tag through ci.yml.

# The form of create-tag, without the v: the packages split the build on its first '-'.
readonly RELEASE_VERSION_FORM='^(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)$'

# Prints the git ref of the docs that the website links: the tag of the release (the argument,
# RELEASE_VERSION), else main. A later move of the docs then breaks no link.
docs_ref() {
  require_release_version_form "$1"
  if [[ -z "$1" ]]; then
    echo main
    return
  fi
  echo "v$1"
}

# Stops on a RELEASE_VERSION (the argument) that is not empty and not of the form of create-tag.
require_release_version_form() {
  if [[ -z "$1" || "$1" =~ $RELEASE_VERSION_FORM ]]; then
    return
  fi
  echo "RELEASE_VERSION '$1' is not the output version of create-tag." >&2
  exit 1
}
