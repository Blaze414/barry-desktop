#!/bin/sh
# Builds the release binary and wraps it in "Barry.app" (no cargo-bundle).
set -e
cd "$(dirname "$0")"
export PATH="$HOME/.cargo/bin:$PATH"
cargo build --release
APP=Barry.app
rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp target/release/barry-desktop "$APP/Contents/MacOS/barry-desktop"
[ -f icon.icns ] && cp icon.icns "$APP/Contents/Resources/icon.icns"
# Self-contained build: the Barry tools and their libraries go inside the app (BARRY_DIR defaults to ~/barry).
BARRY_DIR="${BARRY_DIR:-$HOME/barry}"
if [ -x "$BARRY_DIR/bin/bidentify" ]; then
  scripts/bundle-barry.sh "$BARRY_DIR" "$APP"
else
  echo "note: no Barry build at $BARRY_DIR, so the app will look for one there at run time" >&2
fi
# The oldest macOS the bundled tools were built for (the Rust binary alone would run on 11)
MINOS=$(otool -l "$BARRY_DIR/bin/bidentify" 2>/dev/null | awk '/minos/{print $2; exit}'); MINOS="${MINOS:-12.0}"
cat > "$APP/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleName</key><string>Barry</string>
<key>CFBundleDisplayName</key><string>Barry</string>
<key>CFBundleIdentifier</key><string>local.barry.desktop</string>
<key>CFBundleExecutable</key><string>barry-desktop</string>
<key>CFBundleIconFile</key><string>icon</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleShortVersionString</key><string>0.1.0</string>
<key>LSMinimumSystemVersion</key><string>$MINOS</string>
<key>NSHighResolutionCapable</key><true/>
</dict></plist>
PLIST
codesign --force --sign - "$APP" >/dev/null || { echo "codesign failed" >&2; exit 1; }
echo "built $(pwd)/$APP"
