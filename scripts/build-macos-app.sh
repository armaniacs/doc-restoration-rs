#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
APP_NAME="doc-restoration"
BUNDLE_DIR="$ROOT_DIR/dist/${APP_NAME}.app"
ICONS_DIR="$ROOT_DIR/gui/src-tauri/icons"
VERSION="${VERSION:-0.3.0}"

if [[ ! -s "$ICONS_DIR/icon.png" || ! -s "$ICONS_DIR/icon.icns" || ! -s "$ICONS_DIR/icon.ico" ]]; then
  python3 "$ROOT_DIR/scripts/generate-icon.py"
fi

cargo build --release -p doc-restoration-gui --manifest-path "$ROOT_DIR/Cargo.toml"

TARGET_DIR="${CARGO_TARGET_DIR:-}"
if [[ -z "$TARGET_DIR" ]]; then
  TARGET_DIR="$(python3 -c 'import json, subprocess, sys; print(json.loads(subprocess.check_output(["cargo", "metadata", "--format-version", "1", "--no-deps", "--manifest-path", sys.argv[1]]))["target_directory"])' "$ROOT_DIR/Cargo.toml")"
fi

BIN_PATH="$TARGET_DIR/release/doc-restoration-gui"
if [[ ! -x "$BIN_PATH" ]]; then
  echo "error: built binary not found at $BIN_PATH" >&2
  exit 1
fi

rm -rf "$BUNDLE_DIR"
mkdir -p "$BUNDLE_DIR/Contents/MacOS" "$BUNDLE_DIR/Contents/Resources"
cp "$BIN_PATH" "$BUNDLE_DIR/Contents/MacOS/${APP_NAME}"
chmod +x "$BUNDLE_DIR/Contents/MacOS/${APP_NAME}"
cp "$ICONS_DIR/icon.icns" "$BUNDLE_DIR/Contents/Resources/icon.icns"

cat > "$BUNDLE_DIR/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleDevelopmentRegion</key>
  <string>ja</string>
  <key>CFBundleExecutable</key>
  <string>${APP_NAME}</string>
  <key>CFBundleIconFile</key>
  <string>icon.icns</string>
  <key>CFBundleIdentifier</key>
  <string>dev.doc-restoration.app</string>
  <key>CFBundleInfoDictionaryVersion</key>
  <string>6.0</string>
  <key>CFBundleName</key>
  <string>${APP_NAME}</string>
  <key>CFBundleDisplayName</key>
  <string>doc-restoration</string>
  <key>CFBundlePackageType</key>
  <string>APPL</string>
  <key>CFBundleShortVersionString</key>
  <string>${VERSION}</string>
  <key>CFBundleVersion</key>
  <string>${VERSION}</string>
  <key>LSMinimumSystemVersion</key>
  <string>11.0</string>
  <key>NSHighResolutionCapable</key>
  <true/>
  <key>CFBundleDocumentTypes</key>
  <array>
    <dict>
      <key>CFBundleTypeName</key>
      <string>Document and Image</string>
      <key>CFBundleTypeRole</key>
      <string>Viewer</string>
      <key>CFBundleTypeExtensions</key>
      <array>
        <string>pdf</string>
        <string>png</string>
        <string>jpg</string>
        <string>jpeg</string>
      </array>
    </dict>
  </array>
</dict>
</plist>
EOF

echo "assembled macOS bundle: $BUNDLE_DIR"
