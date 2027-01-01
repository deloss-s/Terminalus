#!/usr/bin/env bash
# Builds the installers on this Mac and puts them into installers/. Nothing is pushed.
#   ci-cd-exec/build.sh            all of them
#   ci-cd-exec/build.sh windows    only one: macos, windows or android
# 1. Installs the tools that are missing.
# 2. Deletes the build that is there, whatever it is.
# 3. Builds a new one from main as it is in this folder.
# 4. Cleans up. What makes the next build fast stays: downloaded packages and compiled libraries.
#
# push.sh reads this file too, for the settings and the functions.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."
export PATH="/opt/homebrew/bin:$PATH"
# Without a UTF-8 locale makensis crashes. With CI set, nothing asks Finder to arrange the window of
# the .dmg, which can keep a build waiting forever.
export LANG=en_US.UTF-8 LC_ALL=en_US.UTF-8 CI=true

# ---- this project ----
platforms="macos windows android"
version_file=src-tauri/tauri.conf.json
version=$(sed -n 's/^ *"version": "\(.*\)",*$/\1/p' "$version_file" | head -1)
installer() {
  case $1 in
    macos) echo "Terminalus_${version}_aarch64.dmg" ;;
    windows) echo "Terminalus_${version}_x64-setup.exe" ;;
    android) echo "Terminalus_${version}_android-arm64.apk" ;;
  esac
}
# Not in the app. The packages are in package-lock.json, package.json also has the names of scripts.
not_in_app=(':!*.md' ':!docs' ':!package.json' ':!build.sh')

tools() {
  npm_packages
  rust aarch64-apple-darwin
  case " $* " in *" windows "*) brew_tools makensis makensis x86_64-w64-mingw32-g++ mingw-w64; rust x86_64-pc-windows-gnu ;; esac
  case " $* " in *" android "*)
    rust aarch64-linux-android
    android_sdk "platforms;android-37.0" "build-tools;37.0.0" "ndk;30.0.16248370"
    export NDK_HOME="${NDK_HOME:-$(ls -d "$ANDROID_HOME"/ndk/* | tail -1)}"
    signing_key ;;
  esac
}

# The app itself is always compiled anew, the libraries stay.
clean() {
  local target
  remove dist src-tauri/target/release/bundle src-tauri/target/*/release/bundle src-tauri/gen/android/app/build
  for target in x86_64-pc-windows-gnu aarch64-linux-android; do own_crates --target "$target"; done
  own_crates
}
own_crates() { (cd src-tauri && cargo clean -q --release "$@" -p terminalus 2>/dev/null) || true; }

build_macos() {
  npx tauri build --bundles app,dmg </dev/null
  publish "src-tauri/target/release/bundle/dmg/Terminalus_${version}_aarch64.dmg" macos
}

build_windows() {
  npx tauri build --target x86_64-pc-windows-gnu --bundles nsis </dev/null
  publish "src-tauri/target/x86_64-pc-windows-gnu/release/bundle/nsis/Terminalus_${version}_x64-setup.exe" windows
}

build_android() {
  npx tauri android build --apk --target aarch64 </dev/null
  publish src-tauri/gen/android/app/build/outputs/apk/universal/release/app-universal-release.apk android
}

# ---- the same in every project with installers ----
fail() { echo "$1" >&2; exit 1; }
say() { printf '\n== %s\n' "$1"; }

[ -n "$version" ] || fail "This project has no version"

# For every installer: the commit it was built from.
state="$(git rev-parse --absolute-git-dir)/ci-cd-exec"
mkdir -p "$state"
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

# <program> <Homebrew package>, and so on: installs the packages whose program is not there.
brew_tools() {
  xcode-select -p >/dev/null 2>&1 || {
    xcode-select --install || true
    fail "Command Line Tools are missing: finish the installation that has just opened, then run this again"
  }
  command -v brew >/dev/null || fail "Install Homebrew first: https://brew.sh"
  local packages=""
  while [ $# -gt 0 ]; do
    command -v "$1" >/dev/null 2>&1 || packages="$packages $2"
    shift 2
  done
  [ -n "$packages" ] || return 0
  say "Installing$packages"
  # shellcheck disable=SC2086
  brew install $packages
}

# The packages of package-lock.json.
npm_packages() {
  brew_tools node node
  [ node_modules/.package-lock.json -nt package-lock.json ] || npm ci
}

# Rust with the given targets.
rust() {
  brew_tools /opt/homebrew/opt/rustup/bin/rustup rustup
  export PATH="/opt/homebrew/opt/rustup/bin:$PATH"
  local target
  rustup default >/dev/null 2>&1 || rustup default stable
  for target in "$@"; do
    rustup target list --installed | grep -x "$target" >/dev/null || rustup target add "$target"
  done
}

# JDK 17 and the parts of the Android SDK, given as sdkmanager names them. Where it asks to accept a
# license, that is yours to answer.
android_sdk() {
  brew_tools /opt/homebrew/opt/openjdk@17/bin/java openjdk@17
  export JAVA_HOME=/opt/homebrew/opt/openjdk@17
  export ANDROID_HOME="${ANDROID_HOME:-/opt/homebrew/share/android-commandlinetools}"
  local manager="$ANDROID_HOME/cmdline-tools/latest/bin/sdkmanager" part folder
  [ -x "$manager" ] || brew install --cask android-commandlinetools
  for part in "$@"; do
    folder="$ANDROID_HOME/$(printf '%s' "$part" | tr ';' '/')"
    [ -d "$folder" ] || "$manager" "$part"
  done
}
newest() { ls -d "$1"/* | sort -V | tail -1; }

# The key makes an update an update: Android refuses a version signed with another one. It is made
# once and must be kept.
signing_key() {
  [ -f src-tauri/gen/android/keystore.properties ] && [ -f src-tauri/gen/android/release.jks ] && return 0
  fail "There is no signing key. Copy yours to src-tauri/gen/android/release.jks and src-tauri/gen/android/keystore.properties.
A phone with Terminalus signed with another key will not take the update."
}

# Gradle may still be writing there for a moment after a build.
remove() { rm -rf "$@" 2>/dev/null || { sleep 3; rm -rf "$@"; } || echo "Not everything could be deleted: $*" >&2; }

# Puts a finished file into installers/.
publish() { # <built file> <platform>
  local to
  to=$(installer "$2")
  mkdir -p installers
  cp "$1" "installers/$to.part"
  mv "installers/$to.part" "installers/$to"
  echo "$built_from" >"$state/$to"
}

extension() {
  case $1 in macos) echo dmg ;; windows) echo exe ;; android) echo apk ;; esac
}

build() { # [platform]...
  local platform
  [ $# -gt 0 ] || set -- $platforms
  for platform in "$@"; do
    case " $platforms " in *" $platform "*) ;; *) fail "Unknown platform: $platform. There are: $platforms" ;; esac
  done
  built_from=$(git rev-parse HEAD)
  if [ -n "$(git status --porcelain)" ]; then
    echo "Also in this build: changes that are not committed yet"
    built_from=uncommitted
  fi
  tools "$@"

  say "Deleting the old build"
  for platform in "$@"; do
    find installers -maxdepth 1 -type f -name "*.$(extension "$platform")" -print -delete 2>/dev/null || true
  done
  # Also when the build fails or is stopped.
  trap 'rm -rf "$work"; clean' EXIT
  clean
  for platform in "$@"; do
    say "Building $(installer "$platform")"
    "build_$platform"
  done
}

# push.sh needs only what is above.
[ "${BASH_SOURCE[0]}" = "$0" ] || return 0

[ "$(git branch --show-current)" = main ] || fail "Switch to main first"
build "$@"
say "Done: $version"
ls -lh installers
