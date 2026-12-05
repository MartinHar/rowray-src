#!/usr/bin/env bash
# Assembles Rowray.app from a built binary and ad-hoc signs it (no Apple account needed).
# Usage: packaging/macos/make-app.sh <path/to/rowray binary> <version> <output dir>
set -euo pipefail
bin="$1"; version="$2"; out="$3"
root="$(cd "$(dirname "$0")/../.." && pwd)"
app="$out/Rowray.app"
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp "$bin" "$app/Contents/MacOS/rowray"
chmod +x "$app/Contents/MacOS/rowray"
sed "s/__VERSION__/$version/g" "$root/packaging/macos/Info.plist" > "$app/Contents/Info.plist"
cp "$root/crates/rowray-app/assets/icon/rowray.icns" "$app/Contents/Resources/Rowray.icns"
plutil -lint "$app/Contents/Info.plist" >/dev/null
codesign --force --deep --sign - "$app"
echo "$app"
