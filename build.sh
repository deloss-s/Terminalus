#!/bin/sh
# Собирает пакеты в release/. Без аргументов: все три платформы.
#   ./build.sh [macos] [windows] [android]
set -eu
cd "$(dirname "$0")"

export PATH="/opt/homebrew/opt/rustup/bin:$PATH"
export JAVA_HOME="${JAVA_HOME:-/opt/homebrew/opt/openjdk@17}"
export ANDROID_HOME="${ANDROID_HOME:-/opt/homebrew/share/android-commandlinetools}"
export NDK_HOME="${NDK_HOME:-$(ls -d "$ANDROID_HOME"/ndk/* | tail -1)}"
# Без UTF-8 локали makensis на macOS падает с bad_alloc.
export LANG=en_US.UTF-8 LC_ALL=en_US.UTF-8
# Не открывать Finder ради оформления окна DMG.
export CI=true

version=$(sed -n 's/^  "version": "\(.*\)",/\1/p' src-tauri/tauri.conf.json)
mkdir -p release
[ -d node_modules ] || npm ci
[ $# -gt 0 ] || set -- macos windows android

for platform; do
  case $platform in
    macos)
      npx tauri build --bundles app,dmg
      cp "src-tauri/target/release/bundle/dmg/Terminalus_${version}_aarch64.dmg" release/ ;;
    windows)
      npx tauri build --target x86_64-pc-windows-gnu --bundles nsis
      cp "src-tauri/target/x86_64-pc-windows-gnu/release/bundle/nsis/Terminalus_${version}_x64-setup.exe" release/ ;;
    android)
      [ -f src-tauri/gen/android/keystore.properties ] || { echo "Нет src-tauri/gen/android/keystore.properties: APK нечем подписать" >&2; exit 1; }
      npx tauri android build --apk --target aarch64
      cp src-tauri/gen/android/app/build/outputs/apk/universal/release/app-universal-release.apk \
        "release/Terminalus_${version}_android-arm64.apk" ;;
    *) echo "Неизвестная платформа: $platform" >&2; exit 1 ;;
  esac
done
ls -lh release
