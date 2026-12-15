#!/usr/bin/env bash
set -euo pipefail

# Packages Switchboard as a native macOS .app bundle so Cmd shortcuts,
# Dock icon, menus, and activation work cleanly.

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PROJECT_DIR="$(cd "$SCRIPT_DIR/.." && pwd)"
APP_NAME="Switchboard"
APP_BUNDLE="$PROJECT_DIR/$APP_NAME.app"
BUILD_PROFILE="${1:-debug}"

cd "$PROJECT_DIR"

if [[ "$BUILD_PROFILE" == "release" ]]; then
    cargo build --release
    BIN_PATH="$PROJECT_DIR/target/release/switchboard"
else
    cargo build
    BIN_PATH="$PROJECT_DIR/target/debug/switchboard"
fi

rm -rf "$APP_BUNDLE"
mkdir -p "$APP_BUNDLE/Contents/MacOS"
mkdir -p "$APP_BUNDLE/Contents/Resources"

cp "$BIN_PATH" "$APP_BUNDLE/Contents/MacOS/switchboard"

if [[ -f "$PROJECT_DIR/assets/AppIcon.icns" ]]; then
    cp "$PROJECT_DIR/assets/AppIcon.icns" "$APP_BUNDLE/Contents/Resources/AppIcon.icns"
fi

cat > "$APP_BUNDLE/Contents/Info.plist" << 'EOF'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleName</key>
    <string>Switchboard</string>
    <key>CFBundleDisplayName</key>
    <string>Switchboard</string>
    <key>CFBundleIdentifier</key>
    <string>dev.switchboard.app</string>
    <key>CFBundleVersion</key>
    <string>0.1.0</string>
    <key>CFBundleShortVersionString</key>
    <string>0.1.0</string>
    <key>CFBundleExecutable</key>
    <string>switchboard</string>
    <key>CFBundleIconFile</key>
    <string>AppIcon</string>
    <key>CFBundlePackageType</key>
    <string>APPL</string>
    <key>LSMinimumSystemVersion</key>
    <string>13.0</string>
    <key>NSHighResolutionCapable</key>
    <true/>
</dict>
</plist>
EOF

echo "Bundled $APP_BUNDLE ($BUILD_PROFILE)"
echo "Launch with: open \"$APP_BUNDLE\""
