# shellcheck shell=bash
# The app for macOS: `build_package` and `test_install`, as in linux.sh.
# The bash of macOS is 3.2: no associative array and no mapfile here.

built_path=target/macos/Gitkree.app
contents_path="$built_path/Contents"
icons_path=crates/gitkree/icons
iconset_path=target/macos/gitkree.iconset
installed_path=/Applications/Gitkree.app
# The oldest macOS for Apple Silicon. The C libraries and the linker read it too.
export MACOSX_DEPLOYMENT_TARGET=11.0
program_path="$installed_path/Contents/MacOS/gitkree"
# The seconds that the app must live. An error of the window stops it at once.
start_seconds=15
# The lines of `otool` that are not a library of another source.
system_lines='^[^[:space:]]|^[[:space:]]+(/System/|/usr/lib/)'

# Builds the app and its zip in dist, with the version <build>. The format <format> is always macos.
build_package() {
  local build=$2 version
  version=${build%%-*}
  require_apple_silicon
  build_program "$build"
  make_app "$version"
  # Without an Apple account: Apple Silicon starts no program without a signature.
  codesign --force --sign - "$built_path"
  zip_app "$version"
}

# Builds the program with the version <build>.
build_program() {
  local build=$1
  GITKREE_BUILD="$build" cargo build --locked --package gitkree --release
}

# Stops when the program needs a library that a Mac does not have, for example one of Homebrew.
check_libraries() {
  local others
  # The first line is the name of the program: it does not start with a space.
  # `otool` has no long options.
  # options-check: keep
  others=$(otool -L "$program_path" | grep --extended-regexp --invert-match "$system_lines" || true)
  if [[ -n $others ]]; then
    fail "the program needs libraries that are not in macOS: $others"
  fi
}

# Stops when the app does not stay open. It opens this repository.
check_start() {
  open "$installed_path" --args "$PWD"
  sleep "$start_seconds"
  # `pgrep` has no long options.
  # options-check: keep
  if ! pgrep -x gitkree; then
    fail "the app stopped"
  fi
  # `pkill` has no long options.
  # options-check: keep
  pkill -x gitkree
}

# Stops when the program and the app do not have the same version.
check_version() {
  local app program
  # `plutil` has no long options.
  # options-check: keep
  app=$(plutil -extract CFBundleShortVersionString raw "$installed_path/Contents/Info.plist")
  program=$("$program_path" --version)
  echo "$program, in the app $app"
  if [[ $program != "gitkree $app-"* ]]; then
    fail "the program and the app have different versions"
  fi
}

fail() {
  echo "FAILED: $1" >&2
  exit 1
}

# Unpacks the only zip of dist in the folder of the apps.
install_app() {
  local zips=(dist/*-macos-arm64.zip)
  if ((${#zips[@]} != 1)) || [[ ! -f ${zips[0]} ]]; then
    fail "expected 1 zip in dist: mise run local:package macos"
  fi
  rm -rf "$installed_path"
  # `ditto` has no long options.
  # options-check: keep
  ditto -x -k "${zips[0]}" /Applications
}

# Puts the files of the app together, with the version <version>.
make_app() {
  local version=$1
  rm -rf target/macos
  mkdir -p "$contents_path/MacOS" "$contents_path/Resources"
  cp target/release/gitkree "$contents_path/MacOS/"
  cp LICENSE crates/gitkree/fonts/Inter-LICENSE.txt "$contents_path/Resources/"
  cp crates/gitkree/grammars/LICENSES.md "$contents_path/Resources/grammars-LICENSES.md"
  make_icon
  cp packaging/macos/Info.plist "$contents_path/"
  set_info CFBundleShortVersionString "$version"
  set_info CFBundleVersion "$version"
  set_info LSMinimumSystemVersion "$MACOSX_DEPLOYMENT_TARGET"
}

# Writes the icon of the app from the PNG files.
make_icon() {
  local size
  mkdir -p "$iconset_path"
  for size in 32 128 256 512; do
    cp "$icons_path/gitkree-$size.png" "$iconset_path/icon_${size}x$size.png"
  done
  # A retina screen uses the file with the double size.
  for size in 16 128 256; do
    cp "$icons_path/gitkree-$((size * 2)).png" "$iconset_path/icon_${size}x$size@2x.png"
  done
  iconutil --convert icns --output "$contents_path/Resources/gitkree.icns" "$iconset_path"
}

# Stops on another system.
require_apple_silicon() {
  # `uname` has no long options.
  # options-check: keep
  if [[ "$(uname -sm)" == "Darwin arm64" ]]; then
    return
  fi
  echo "The package for macOS needs a Mac with Apple Silicon" >&2
  exit 1
}

# Writes the text <value> for <key> in the Info.plist of the app.
set_info() {
  local key=$1 value=$2
  # `plutil` has no long options.
  # options-check: keep
  plutil -replace "$key" -string "$value" "$contents_path/Info.plist"
}

# Installs the zip of dist, checks the app and starts it. It replaces the installed app.
test_install() {
  if [[ -z ${CI:-} ]]; then
    fail "on a Mac, this task runs only in the CI"
  fi
  install_app
  codesign --strict --verify "$installed_path"
  check_version
  check_libraries
  check_start
}

# Writes the zip of the release, with the version <version>.
zip_app() {
  local version=$1
  mkdir -p dist
  rm -f dist/*-macos-arm64.zip
  # `ditto` has no long options.
  # options-check: keep
  ditto -c -k --keepParent "$built_path" "dist/gitkree-$version-macos-arm64.zip"
}
