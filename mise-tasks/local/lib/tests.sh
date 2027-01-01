# shellcheck shell=bash
# The tests of the tasks load this file: mise-tasks/local/test-publish-homebrew-cask and
# mise-tasks/local/test-version.

# Global: each test adds 1 when it fails, and report reads it.
failures=0
# Global: isolate_git makes this folder, and the tests put their repositories in it.
work_path=""

commit() {
  git -c user.email=test@example.invalid -c user.name=test commit --allow-empty --message="$1" \
    --quiet
}

# A hook exports GIT_DIR and the like: without unset, the tests write in the project. Without the
# configuration of the computer, no hook and no signature run. The argument is the name of the task.
isolate_git() {
  local name names task="$1"
  # errexit does not see a failure in a process substitution: thus a variable first.
  names=$(git rev-parse --local-env-vars)
  while read -r name; do
    unset "$name"
  done <<<"$names"
  # The tests read the English messages of git: other languages change "fatal: ".
  export GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_NOSYSTEM=1 LC_ALL=C
  # macOS has no long option for mktemp: mkdir needs none, and it fails on a folder that exists.
  work_path="$(temporary_folder)/gitkree-$task.$$.$RANDOM"
  mkdir "$work_path"
  trap remove_work_folder EXIT
}

# macOS has no long option for rm: find needs none.
remove_work_folder() {
  find "$work_path" -delete
}

# Stops with an error when a test failed. The argument is the name of the task.
report() {
  if ((failures > 0)); then
    echo "local:$1: $failures test(s) failed." >&2
    exit 1
  fi
  echo "local:$1: all the tests pass."
}

# Prints the folder of the user if it exists, else the shared one: in the folder of the user,
# another user cannot take the name first. A container can get XDG_RUNTIME_DIR without its folder.
temporary_folder() {
  if [[ -d "${XDG_RUNTIME_DIR:-}" && -w "${XDG_RUNTIME_DIR:-}" ]]; then
    echo "$XDG_RUNTIME_DIR"
    return
  fi
  echo "${TMPDIR:-/tmp}"
}
