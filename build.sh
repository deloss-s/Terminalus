#!/bin/sh
# Builds the packages into release/, replacing older versions. No arguments: all three platforms.
#   ./build.sh [macos] [windows] [android]
set -eu
cd "$(dirname "$0")"

export PATH="/opt/homebrew/opt/rustup/bin:$PATH"
export JAVA_HOME="${JAVA_HOME:-/opt/homebrew/opt/openjdk@17}"
export ANDROID_HOME="${ANDROID_HOME:-/opt/homebrew/share/android-commandlinetools}"
export NDK_HOME="${NDK_HOME:-$(ls -d "$ANDROID_HOME"/ndk/* | tail -1)}"
# Without a UTF-8 locale makensis on macOS dies with bad_alloc.
export LANG=en_US.UTF-8 LC_ALL=en_US.UTF-8
# Do not open Finder to decorate the DMG window.
export CI=true

version=$(sed -n 's/^  "version": "\(.*\)",/\1/p' src-tauri/tauri.conf.json)
mkdir -p release

# Puts a package into release/ and removes older versions of the same package.
release() {
  cp "$1" "release/Terminalus_${version}_$2"
  for old in release/Terminalus_*_"$2"; do
    [ "$old" = "release/Terminalus_${version}_$2" ] || rm -- "$old"
  done
}

[ -d node_modules ] || npm ci
[ $# -gt 0 ] || set -- macos windows android

for platform; do
  case $platform in
    macos)
      npx tauri build --bundles app,dmg
      release "src-tauri/target/release/bundle/dmg/Terminalus_${version}_aarch64.dmg" aarch64.dmg ;;
    windows)
      npx tauri build --target x86_64-pc-windows-gnu --bundles nsis
      release "src-tauri/target/x86_64-pc-windows-gnu/release/bundle/nsis/Terminalus_${version}_x64-setup.exe" x64-setup.exe ;;
    android)
      [ -f src-tauri/gen/android/keystore.properties ] || { echo "src-tauri/gen/android/keystore.properties is missing: nothing to sign the APK with" >&2; exit 1; }
      npx tauri android build --apk --target aarch64
      release src-tauri/gen/android/app/build/outputs/apk/universal/release/app-universal-release.apk android-arm64.apk ;;
    *) echo "Unknown platform: $platform" >&2; exit 1 ;;
  esac
done
ls -lh release
