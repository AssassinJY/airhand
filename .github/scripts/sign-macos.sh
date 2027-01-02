#!/bin/bash
# Run only on the ephemeral macOS signing runner. Never execute build inputs.
set -euo pipefail
umask 077
: "${MACOS_P12_BASE64:?}" "${MACOS_P12_PASSWORD:?}" "${VERSION:?}" "${RUNNER_TEMP:?}"

[[ "$VERSION" =~ ^0\.6\.0-sun\.[1-9][0-9]*$ ]]
bundle_id=app.airhand.desktop
identity=44293758c02555088674f74aa46d54db85a28a58
expected="designated => identifier \"$bundle_id\" and certificate leaf = H\"$identity\""
file="Airhand_${VERSION}_macos-arm64.dmg"
work=$(mktemp -d "$RUNNER_TEMP/airhand.XXXXXXXX")
keychain="$work/signing.keychain-db"
mountpoint="$work/mount"
volume="$work/volume"
app="$volume/Airhand.app"
plist="$app/Contents/Info.plist"
mounted=false
keychain_created=false
cleanup() {
  if $keychain_created; then security delete-keychain "$keychain" || true; fi
  if $mounted; then hdiutil detach "$mountpoint" || return; fi
  rm -rf "$work"
}
trap cleanup EXIT

mkdir "$volume" dist
hdiutil attach -readonly -nobrowse -mountpoint "$mountpoint" "input/$file"
mounted=true
for path in Airhand.app Airhand.app/Contents Airhand.app/Contents/Info.plist \
            Airhand.app/Contents/MacOS Airhand.app/Contents/MacOS/airhand; do
  test ! -L "$mountpoint/$path"
done
ditto "$mountpoint/Airhand.app" "$app"
hdiutil detach "$mountpoint"
mounted=false

test "$(/usr/libexec/PlistBuddy -c 'Print :CFBundleIdentifier' "$plist")" = "$bundle_id"
test "$(/usr/libexec/PlistBuddy -c 'Print :CFBundleExecutable' "$plist")" = airhand
test "$(/usr/libexec/PlistBuddy -c 'Print :CFBundleShortVersionString' "$plist")" = "${VERSION%%-*}"
test "$(/usr/libexec/PlistBuddy -c 'Print :AirhandVersion' "$plist")" = "$VERSION"
test "$(lipo -archs "$app/Contents/MacOS/airhand")" = arm64
codesign --verify --deep --strict "$app"
codesign -d --entitlements - "$app" > "$work/before"

password=$(openssl rand -hex 32)
security create-keychain -p "$password" "$keychain"
keychain_created=true
security unlock-keychain -p "$password" "$keychain"
printf '%s' "$MACOS_P12_BASE64" | base64 -D > "$work/key.p12"
security import "$work/key.p12" -k "$keychain" -P "$MACOS_P12_PASSWORD" -T /usr/bin/codesign
rm "$work/key.p12"
unset MACOS_P12_PASSWORD MACOS_P12_BASE64
security set-key-partition-list -S apple-tool:,apple:,codesign: -s -k "$password" "$keychain" >/dev/null
security list-keychains -d user -s "$keychain"
codesign --force --keychain "$keychain" --sign "$identity" --timestamp=none \
  --options runtime --preserve-metadata=entitlements "$app"
security delete-keychain "$keychain"
keychain_created=false

ln -s /Applications "$volume/Applications"
hdiutil create -quiet -volname Airhand -srcfolder "$volume" -fs HFS+ -format UDZO "dist/$file"
hdiutil verify "dist/$file"
hdiutil attach -readonly -nobrowse -mountpoint "$mountpoint" "dist/$file"
mounted=true
codesign --verify --deep --strict "$mountpoint/Airhand.app"
codesign -d --entitlements - "$mountpoint/Airhand.app" > "$work/after"
cmp "$work/before" "$work/after"
actual=$(codesign -dr- "$mountpoint/Airhand.app")
printf 'arm64 %s\n' "$actual"
test "$actual" = "$expected"
