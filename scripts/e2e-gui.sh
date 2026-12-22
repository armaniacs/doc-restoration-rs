#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
APP_BUNDLE="$ROOT_DIR/dist/doc-restoration.app"

for asset in gui/dist/index.html gui/dist/styles.css gui/dist/app.js; do
  if [[ ! -s "$ROOT_DIR/$asset" ]]; then
    echo "error: missing or empty frontend asset: $asset" >&2
    exit 1
  fi
done

node --check "$ROOT_DIR/gui/dist/app.js"
bash -n "$ROOT_DIR/scripts/build-macos-app.sh"
bash -n "$ROOT_DIR/scripts/e2e-gui.sh"

cargo test --offline -p doc-restoration-gui --manifest-path "$ROOT_DIR/Cargo.toml"

if [[ "$(uname -s)" == "Darwin" ]]; then
  "$ROOT_DIR/scripts/build-macos-app.sh"
  plutil -lint "$APP_BUNDLE/Contents/Info.plist"
  [[ -x "$APP_BUNDLE/Contents/MacOS/doc-restoration" ]]
  file "$APP_BUNDLE/Contents/MacOS/doc-restoration" | grep -q "Mach-O"
  [[ -s "$APP_BUNDLE/Contents/Resources/icon.icns" ]]
  file "$APP_BUNDLE/Contents/Resources/icon.icns" | grep -q "Mac OS X icon"
fi

echo "e2e-gui: OK"
