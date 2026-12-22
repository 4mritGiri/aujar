#!/usr/bin/env bash
# Build Aujar.app from release binaries, and zip it.
#
#   packaging/macos/make-app.sh <binaries dir> <version> <output zip>
#
# <binaries dir> holds `aujar` and `aujar-ui` (e.g. target/aarch64-apple-darwin/release).
# Runs on macOS (sips, iconutil, codesign, ditto). The bundle is signed ad hoc: Gatekeeper
# still asks on first open (see packaging/macos/README.md), but macOS can tell builds apart
# for the Accessibility and Screen Recording permissions. A Developer ID signature and
# notarisation would replace the `codesign -s -` line.
set -euo pipefail

bin_dir=${1:?binaries directory}
version=${2:?version}
output=${3:?output zip}

here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../.." && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

stage="$work/stage"
app="$stage/Aujar.app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"

# Both programs inside the bundle: the UI starts the daemon beside it, and macOS then counts
# the daemon's shortcut listener as Aujar's for the Accessibility permission.
install -m 755 "$bin_dir/aujar-ui" "$bin_dir/aujar" "$app/Contents/MacOS/"
sed "s/@VERSION@/${version}/g" "$here/Info.plist" > "$app/Contents/Info.plist"
plutil -lint "$app/Contents/Info.plist"

# The icon, from the packaged 256 px PNG (the largest there is).
source_png="$root/packaging/icons/hicolor/256x256/apps/aujar.png"
iconset="$work/Aujar.iconset"
mkdir "$iconset"
for size in 16 32 128 256; do
    sips -z "$size" "$size" "$source_png" --out "$iconset/icon_${size}x${size}.png" >/dev/null
done
for size in 16 32 128; do
    double=$((size * 2))
    sips -z "$double" "$double" "$source_png" --out "$iconset/icon_${size}x${size}@2x.png" >/dev/null
done
iconutil -c icns "$iconset" -o "$app/Contents/Resources/Aujar.icns"

cp "$root/LICENSE" "$app/Contents/Resources/"

codesign --force --deep --sign - "$app"
codesign --verify --deep --strict "$app"

# The archive: Aujar.app and its install notes side by side.
cp "$here/README.md" "$stage/"
mkdir -p "$(dirname "$output")"
ditto -c -k --sequesterRsrc "$stage" "$output"
echo "built $output"
