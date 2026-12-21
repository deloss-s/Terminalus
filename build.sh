#!/bin/sh
# Builds the packages into release/, replacing older versions. No arguments: all three platforms.
#   ./build.sh [macos] [windows] [android]
#   ./build.sh publish   puts the packages of this version on the git server
#                        as release v<version>, the only release there; the
#                        commit must be pushed. Older tags stay. The same
#                        release goes to GitHub too if the remote origin-gh
#                        points there (needs gh, signed in).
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


# The git server's API, with the login git uses for it.
api() {
  method=$1 path=$2
  shift 2
  creds=$(printf 'protocol=https\nhost=%s\n\n' "$server" | git credential fill)
  user=$(printf '%s\n' "$creds" | sed -n 's/^username=//p')
  pass=$(printf '%s\n' "$creds" | sed -n 's/^password=//p')
  # On stdin, so that the password is not in the process list.
  printf 'user = "%s:%s"\n' "$user" "$pass" |
    curl -sS --fail-with-body -K - -X "$method" "https://$server/api/v1/repos/$repo$path" "$@"
}

# The notes are those of the commit that set the version.
publish() {
  remote=$(git remote get-url origin)
  server=$(printf '%s' "$remote" | sed -E 's#^https://([^/]+)/.*#\1#')
  repo=$(printf '%s' "$remote" | sed -E 's#^https://[^/]+/##; s#\.git$##')
  tag="v$version"
  files=$(ls release/Terminalus_"${version}"_* 2>/dev/null) || { echo "No packages of $version in release/: build them first" >&2; exit 1; }
  [ -z "$(git status --porcelain)" ] || { echo "Commit the changes first" >&2; exit 1; }
  git fetch -q origin
  [ "$(git rev-parse HEAD)" = "$(git rev-parse origin/main)" ] || { echo "Push main first" >&2; exit 1; }

  if id=$(api GET "/releases/tags/$tag" 2>/dev/null | jq -er .id); then
    echo "Release $tag exists, replacing its files"
  else
    body=$(jq -n --arg tag "$tag" --arg sha "$(git rev-parse HEAD)" --arg notes "$(git log -1 --format=%B -- src-tauri/tauri.conf.json | sed '/^Co-Authored-By/d')" \
      '{tag_name: $tag, target_commitish: $sha, name: $tag, body: $notes}')
    id=$(api POST /releases -H 'Content-Type: application/json' -d "$body" | jq -er .id)
    git fetch -q --tags origin
  fi
  for file in $files; do
    name=$(basename "$file")
    old=$(api GET "/releases/$id/assets" | jq -r --arg n "$name" '.[] | select(.name == $n) | .id')
    [ -z "$old" ] || api DELETE "/releases/$id/assets/$old" >/dev/null
    api POST "/releases/$id/assets?name=$name" -F "attachment=@$file" >/dev/null
    echo "Uploaded $name"
  done
  # Only after the new one is complete: there is always one to download.
  for old in $(api GET "/releases?limit=50" | jq -r --arg tag "$tag" '.[] | select(.tag_name != $tag) | .id'); do
    api DELETE "/releases/$old" >/dev/null
    echo "Removed the older release $old"
  done
  echo "https://$server/$repo/releases/tag/$tag"
  github
}

# The same release on GitHub, the only one there too.
github() {
  gh_repo=$(git remote get-url origin-gh 2>/dev/null | sed -nE 's#\.git$##; s#^https://github\.com/##p')
  [ -n "$gh_repo" ] || return 0
  command -v gh >/dev/null || { echo "Install gh to publish on GitHub too" >&2; exit 1; }
  git push -q origin-gh "$tag"
  if gh release view "$tag" -R "$gh_repo" >/dev/null 2>&1; then
    echo "GitHub release $tag exists, replacing its files"
    gh release upload "$tag" $files -R "$gh_repo" --clobber
  else
    git log -1 --format=%B -- src-tauri/tauri.conf.json | sed '/^Co-Authored-By/d' |
      gh release create "$tag" $files -R "$gh_repo" --verify-tag --title "$tag" --notes-file - >/dev/null
  fi
  echo "Uploaded the packages to GitHub"
  for old in $(gh release list -R "$gh_repo" --limit 50 --json tagName -q ".[] | select(.tagName != \"$tag\") | .tagName"); do
    gh release delete "$old" -R "$gh_repo" --yes
    echo "Removed the older GitHub release $old"
  done
  echo "https://github.com/$gh_repo/releases/tag/$tag"
}

[ "${1-}" = publish ] && { publish; exit; }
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
