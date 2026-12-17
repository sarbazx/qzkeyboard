#!/bin/sh
# Build a release qzkeyboard.app in target/release/bundle/ with the logo
# as its icon (assets/AppIcon.icns; regenerate with scripts/make-icon.sh).
set -eu
cd "$(dirname "$0")/.."

version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1)
# BIN: an already-built binary (CI passes a universal one); default builds it.
if [ -z "${BIN:-}" ]; then
    cargo build --release
    BIN=target/release/qzkeyboard
fi

app=target/release/bundle/qzkeyboard.app
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp "$BIN" "$app/Contents/MacOS/qzkeyboard"
cp assets/AppIcon.icns "$app/Contents/Resources/AppIcon.icns"

cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleName</key><string>qzkeyboard</string>
    <key>CFBundleDisplayName</key><string>qzkeyboard</string>
    <key>CFBundleIdentifier</key><string>kz.qzkeyboard</string>
    <key>CFBundleExecutable</key><string>qzkeyboard</string>
    <key>CFBundleIconFile</key><string>AppIcon</string>
    <key>CFBundlePackageType</key><string>APPL</string>
    <key>CFBundleShortVersionString</key><string>$version</string>
    <key>CFBundleVersion</key><string>$version</string>
    <key>LSMinimumSystemVersion</key><string>11.0</string>
    <key>NSHighResolutionCapable</key><true/>
</dict>
</plist>
PLIST

echo "built $app"
