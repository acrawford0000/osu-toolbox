#!/usr/bin/env bash
# Run from the checkout after the native release build. Smoke the extracted payload.
set -euo pipefail

archive="$PWD/packages-out/$SLINT_ARCHIVE"
icons=apps/desktop/toolbox/src-tauri/icons
stage=$(mktemp -d)
mkdir "$stage/unpacked"

case "$PLATFORM" in
  linux-x64)
    folder=osu-toolbox-slint
    resources=$folder
    executable=$folder/toolbox-slint
    mkdir "$stage/$folder"
    cp "$icons/icon.png" "$stage/$folder/"
    ;;
  macos-x64)
    folder='osu! Toolbox Slint.app'
    resources="$folder/Contents/Resources"
    executable="$folder/Contents/MacOS/toolbox-slint"
    mkdir -p "$stage/$folder/Contents/MacOS" "$stage/$resources"
    cp "$icons/icon.icns" "$stage/$resources/"
    cat > "$stage/$folder/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleIdentifier</key><string>dev.acrawford.osu-toolbox.slint</string>
  <key>CFBundleName</key><string>osu! Toolbox Slint</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleExecutable</key><string>toolbox-slint</string>
  <key>CFBundleIconFile</key><string>icon.icns</string>
  <key>CFBundleShortVersionString</key><string>$VERSION</string>
  <key>CFBundleVersion</key><string>$VERSION</string>
  <key>NSHighResolutionCapable</key><true/>
</dict>
</plist>
PLIST
    plutil -lint "$stage/$folder/Contents/Info.plist"
    ;;
  *) echo "Unsupported Slint platform: $PLATFORM" >&2; exit 1 ;;
esac

install -m 755 target/release/toolbox-slint "$stage/$executable"
cp -R slint-resources/. "$stage/$resources/"
cat > "$stage/$resources/README.txt" <<README
osu! Toolbox Slint preview $VERSION · $PLATFORM
$SOURCE

Extract the entire archive before opening the app. On Linux run ./toolbox-slint.
Use --software for CPU rendering or --replay-viewer for the standalone viewer.
This preview uses separate native preferences. Account actions can affect shared login.
See THIRD_PARTY_NOTICES.md and the license files.
README

if [[ "$PLATFORM" == linux-x64 ]]; then
  tar -czf "$archive" -C "$stage" "$folder"
  tar -xzf "$archive" -C "$stage/unpacked"
else
  codesign --force --sign - "$stage/$folder"
  ditto -c -k --sequesterRsrc --keepParent "$stage/$folder" "$archive"
  ditto -x -k "$archive" "$stage/unpacked"
  codesign --verify --deep --strict --verbose "$stage/unpacked/$folder"
fi

cd "$stage/unpacked"
test -x "$executable"
test -s "$resources/THIRD_PARTY_NOTICES.md"
test -s "$resources/licenses/GPL-3.0.txt"
test -s "$resources/packages/ui/native/Inter-LICENSE.txt"
test -s "$resources/third-party/i-slint-renderer-femtovg/LICENSES/GPL-3.0-only.txt"
if [[ "$PLATFORM" == linux-x64 ]]; then
  file "$executable" | grep 'ELF 64-bit.*x86-64'
  xvfb-run -a "$executable" --software --smoke
else
  lipo "$executable" -verify_arch x86_64
  "$executable" --software --smoke
fi
