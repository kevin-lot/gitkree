# shellcheck shell=bash
# mise-tasks/local/sign-package-repos and mise-tasks/local/test-version load this file.

# Prints the git ref of the docs that the website links: the tag of the release (the argument,
# RELEASE_VERSION), else main. A later move of the docs then breaks no link.
docs_ref() {
  if [[ -z "$1" ]]; then
    echo main
    return
  fi
  echo "v$1"
}
