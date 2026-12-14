#!/bin/bash
# Only run on an ephemeral macOS signing runner. Never execute the build inputs.
set -euo pipefail
umask 077
: "${MACOS_P12_BASE64:?}" "${MACOS_P12_PASSWORD:?}" "${VERSION:?}" "${RUNNER_TEMP:?}"
identity=44293758c02555088674f74aa46d54db85a28a58
expected="designated => identifier \"app.airhand.client\" and certificate leaf = H\"$identity\""
work=$(mktemp -d "$RUNNER_TEMP/airhand.XXXXXXXX")
keychain="$work/signing.keychain-db"
mount="$work/mount"
cleanup() {
  security delete-keychain "$keychain" || true
  if mount | grep -Fq " on $mount ("; then hdiutil detach "$mount" || return; fi
  rm -rf "$work"
}
trap cleanup EXIT
password=$(openssl rand -hex 32)
security create-keychain -p "$password" "$keychain"
security unlock-keychain -p "$password" "$keychain"
printf '%s' "$MACOS_P12_BASE64" | base64 -D > "$work/key.p12"
security import "$work/key.p12" -k "$keychain" -P "$MACOS_P12_PASSWORD" -T /usr/bin/codesign
rm "$work/key.p12"
unset MACOS_P12_PASSWORD MACOS_P12_BASE64
security set-key-partition-list -S apple-tool:,apple:,codesign: -s -k "$password" "$keychain" >/dev/null
security list-keychains -d user -s "$keychain"
mkdir dist
for arch in arm64 x64; do
  file="Airhand_${VERSION}_macos-$arch.dmg"
  dir="$work/$arch"
  app="$dir/Airhand.app"
  mkdir "$dir"
  hdiutil attach -readonly -nobrowse -mountpoint "$mount" "input/$file"
  test ! -L "$mount/Airhand.app"
  ditto "$mount/Airhand.app" "$app"
  hdiutil detach "$mount"
  ln -s /Applications "$dir/Applications"
  test "$(/usr/libexec/PlistBuddy -c 'Print :CFBundleShortVersionString' "$app/Contents/Info.plist")" = "$VERSION"
  lipo "$app/Contents/MacOS/airhand" -verify_arch "${arch/x64/x86_64}"
  codesign -d --entitlements - "$app" > "$work/before"
  codesign --force --keychain "$keychain" --sign "$identity" --timestamp=none \
    --options runtime --preserve-metadata=entitlements "$app"
  hdiutil create -quiet -volname Airhand -srcfolder "$dir" -format UDZO "dist/$file"
  hdiutil attach -readonly -nobrowse -mountpoint "$mount" "dist/$file"
  codesign --verify --deep --strict "$mount/Airhand.app"
  codesign -d --entitlements - "$mount/Airhand.app" > "$work/after"
  cmp "$work/before" "$work/after"
  actual=$(codesign -dr- "$mount/Airhand.app")
  echo "$arch $actual"
  test "$actual" = "$expected"
  hdiutil detach "$mount"
done
