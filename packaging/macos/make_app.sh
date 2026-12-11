#!/usr/bin/env bash
set -euo pipefail

version="${1:?usage: make_app.sh VERSION}"
root="$(cd "$(dirname "$0")/../.." && pwd)"
out="$root/dist"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
app="$work/dmg/OxyInspect.app"
iconset="$work/oxyinspect.iconset"
bin="$app/Contents/MacOS/oxyinspect"

mkdir -p "$out" "$app/Contents/MacOS" "$app/Contents/Resources" "$iconset"
lipo -create -output "$bin" \
  "$root/target/aarch64-apple-darwin/dist/oxyinspect" \
  "$root/target/x86_64-apple-darwin/dist/oxyinspect"
lipo "$bin" -verify_arch arm64 x86_64

icon="$root/packaging/icons/oxyinspect.png"
for size in 16 32 128 256 512; do
  sips -z "$size" "$size" "$icon" --out "$iconset/icon_${size}x${size}.png" >/dev/null
  large=$((size * 2))
  sips -z "$large" "$large" "$icon" --out "$iconset/icon_${size}x${size}@2x.png" >/dev/null
done
iconutil -c icns -o "$app/Contents/Resources/oxyinspect.icns" "$iconset"

sed -e "s/@VERSION@/$version/g" "$root/packaging/macos/Info.plist.in" > "$app/Contents/Info.plist"
plutil -lint "$app/Contents/Info.plist"
cp "$root/LICENSE-MIT" "$root/LICENSE-APACHE" "$root/assets/OFL-Inter.txt" "$app/Contents/Resources/"
codesign --force --sign - "$app"
codesign --verify --strict "$app"
test "$("$bin" --version)" = "OxyInspect $version"

ln -s /Applications "$work/dmg/Applications"
cp "$root/README.md" "$work/dmg/"
dmg="$out/OxyInspect-$version-macos-universal.dmg"

# Disk image creation can briefly lose access to the staging folder on CI.
for attempt in 1 2 3 4 5; do
  if hdiutil create -volname "OxyInspect $version" -srcfolder "$work/dmg" -ov -format UDZO "$dmg" &&
     hdiutil verify "$dmg"; then
    exit 0
  fi
  sleep $((attempt * 5))
done
exit 1
