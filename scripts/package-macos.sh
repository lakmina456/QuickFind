#!/usr/bin/env bash
# Build a universal (Apple silicon and Intel) QuickFind.app, sign it with the hardened
# runtime, pack it in a .dmg, notarize and staple it, and fill in the Homebrew cask.
#   scripts/package-macos.sh [version]
# Runs on macOS (the release workflow uses macos-latest). Signing and notarizing run only
# when these are set; without them the .dmg is unsigned and Gatekeeper blocks it:
#   MACOS_SIGN_IDENTITY   "Developer ID Application: Name (TEAMID)", already in the keychain
#   APPLE_ID, APPLE_TEAM_ID, APPLE_APP_PASSWORD   for notarytool (an app-specific password)
#   MACOS_BUNDLE_ID       reverse-DNS id registered with Apple (placeholder below otherwise)
set -euo pipefail
cd "$(dirname "$0")/.."
root=$PWD
version=${1:-$(sed -n 's/^version *= *"\(.*\)"/\1/p' app/Cargo.toml | head -1)}
bundle_id=${MACOS_BUNDLE_ID:-io.github.lakmina456.QuickFind}
copyright=${QUICKFIND_COPYRIGHT:-}
target=${CARGO_TARGET_DIR:-$root/app/target}
dist=$root/dist
rm -rf "$dist" && mkdir -p "$dist"

rustup target add aarch64-apple-darwin x86_64-apple-darwin
(cd app && cargo build --release --target aarch64-apple-darwin && cargo build --release --target x86_64-apple-darwin)

app=$dist/QuickFind.app
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
lipo -create -output "$app/Contents/MacOS/QuickFind" \
  "$target/aarch64-apple-darwin/release/QuickFind" "$target/x86_64-apple-darwin/release/QuickFind"
sed -e "s/__VERSION__/$version/g" -e "s/__BUNDLE_ID__/$bundle_id/" -e "s/__COPYRIGHT__/$copyright/" \
  packaging/macos/Info.plist > "$app/Contents/Info.plist"

# Icon: build an .icns from the 256 px PNG (sips and iconutil ship with macOS).
iconset=$(mktemp -d)/QuickFind.iconset
mkdir -p "$iconset"
for s in 16 32 64 128 256; do
  sips -z $s $s app/assets/QuickFind.png --out "$iconset/icon_${s}x${s}.png" >/dev/null
done
for s in 16 32 128; do cp "$iconset/icon_$((s*2))x$((s*2)).png" "$iconset/icon_${s}x${s}@2x.png"; done
iconutil -c icns "$iconset" -o "$app/Contents/Resources/QuickFind.icns"

if [ -n "${MACOS_SIGN_IDENTITY:-}" ]; then
  codesign --force --options runtime --timestamp \
    --entitlements packaging/macos/entitlements.plist \
    --sign "$MACOS_SIGN_IDENTITY" "$app"
  codesign --verify --strict --verbose=2 "$app"
else
  echo "MACOS_SIGN_IDENTITY not set: the app is not signed and Gatekeeper will block it."
fi

dmg=$dist/QuickFind-$version-macos-universal.dmg
staging=$(mktemp -d)
cp -R "$app" "$staging/"
ln -s /Applications "$staging/Applications"
hdiutil create -volname QuickFind -srcfolder "$staging" -ov -format UDZO "$dmg"

if [ -n "${MACOS_SIGN_IDENTITY:-}" ]; then
  codesign --force --timestamp --sign "$MACOS_SIGN_IDENTITY" "$dmg"
  if [ -n "${APPLE_ID:-}" ] && [ -n "${APPLE_TEAM_ID:-}" ] && [ -n "${APPLE_APP_PASSWORD:-}" ]; then
    xcrun notarytool submit "$dmg" --apple-id "$APPLE_ID" --team-id "$APPLE_TEAM_ID" \
      --password "$APPLE_APP_PASSWORD" --wait
    xcrun stapler staple "$dmg"
  else
    echo "Apple notarizing details not set: the .dmg is signed but not notarized."
  fi
fi

sha=$(shasum -a 256 "$dmg" | cut -d' ' -f1)
sed -e "s/__VERSION__/$version/" -e "s/__SHA256__/$sha/" packaging/macos/quickfind.rb > "$dist/quickfind.rb"
(cd "$dist" && shasum -a 256 ./*.dmg > SHA256SUMS-macos.txt)
ls -la "$dist"
